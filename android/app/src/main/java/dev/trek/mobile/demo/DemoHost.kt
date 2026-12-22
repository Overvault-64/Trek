package dev.trek.mobile.demo

import dev.trek.mobile.model.Look
import dev.trek.mobile.model.MacLook
import dev.trek.mobile.net.ConnectionState
import dev.trek.mobile.net.HostLink
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.net.TrekConnection
import dev.trek.mobile.proto.AddNoteImage
import dev.trek.mobile.proto.NoteAssetRequest
import dev.trek.mobile.proto.NoteFileRequest
import dev.trek.mobile.proto.AnswerResponse
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.HomeMessage
import dev.trek.mobile.proto.HostInfo
import dev.trek.mobile.proto.Item
import dev.trek.mobile.proto.Queued
import dev.trek.mobile.proto.ServerMessage
import dev.trek.mobile.proto.SnoozePreset
import dev.trek.mobile.proto.ThreadAction
import dev.trek.mobile.proto.ThreadSummary
import dev.trek.mobile.proto.effortLabel
import java.time.LocalTime
import java.time.ZonedDateTime
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonObject

/** What the demo's computer has on it: its threads as they are, all of them settled, or none (`-TrekDemoEmpty` on the iPhone). */
enum class DemoStage {
    BUSY, QUIET, EMPTY;

    internal fun set(data: DemoData) = when (this) {
        BUSY -> Unit
        QUIET -> data.threads.replaceAll {
            it.copy(
                section = "settled", run_state = "idle", needs = null, needs_thread = null, unseen = false, pinned = false, activity = null,
                working_since = null, sub_agents = null, background = null, background_tasks = null, busy_in_background = false,
            )
        }
        EMPTY -> data.threads.clear()
    }
}

/**
 * The demo's pretend computer, answering as Trek on a computer does: its threads, transcripts and
 * requests, a turn that runs when a message is sent, and answers that carry a thread on. Nothing
 * leaves the phone.
 */
class DemoHost(
    private val scope: CoroutineScope,
    private val listener: TrekConnection.Listener,
    private val id: String = ID,
    private val name: String = NAME,
    stage: DemoStage = DemoStage.BUSY,
) : HostLink {
    private val lock = Any()
    private var data = DemoData(System.currentTimeMillis())
    private var reads = DemoReads(data)
    private var subAgents = DemoSubAgents(data.now)
    private val study = DemoStudy(data)

    // Once every thread is there, study's too.
    init { stage.set(data) }

    private val integrations = DemoIntegrations(System.currentTimeMillis())
    private val turns = mutableMapOf<String, MutableList<Job>>()
    private var started = false
    private var made = 0
    private val cards = DemoCardPlay(::append, ::replace) { tid, ms, step -> later(tid, ms, step) }
    private var vizRunning = false
    private val uploads = DemoUploads()

    override fun start() {
        synchronized(lock) {
            if (started) return
            started = true
        }
        scope.launch {
            listener.onState(ConnectionState.Searching("Connecting…"))
            delay(150)
            listener.onState(ConnectionState.Connected(ADDRESS))
            listener.onWelcome(HostInfo(id, name, "0.4.82"), ADDRESS, emptyList(), FEATURES)
            synchronized(lock) {
                // Sub-agents' threads aren't listed: they come as unlisted rows, as a computer sends them.
                val (unlisted, listed) = data.threads.partition { it.parent_id != null }
                deliver(ServerMessage.Snapshot(listed, data.projects, data.agents, unlisted, look = MacLook.of(Look.Trek, null)))
                cards.start()
            }
        }
    }

    override fun stop() {
        synchronized(lock) {
            started = false
            turns.values.flatten().forEach { it.cancel() }
            turns.clear()
        }
        listener.onState(ConnectionState.Stopped)
    }

    override fun wake() = Unit

    override fun send(message: ClientMessage): Boolean {
        synchronized(lock) {
            if (!started) return false
            when (message) {
                is ClientMessage.MarkSeen -> update(message.threadId) { it.copy(unseen = false) }
                else -> Unit
            }
        }
        return true
    }

    override suspend fun request(message: ClientMessage, timeoutMs: Long): ServerMessage {
        // A computer takes a moment: so does this one. A piece of a file takes longer, as over Wi-Fi.
        delay(if (message is ClientMessage.UploadPart) 370 else 120)
        return synchronized(lock) {
            if (!started) throw RequestFailed("$name isn't connected.")
            answer(message)
        }
    }

    private fun answer(m: ClientMessage): ServerMessage = when (m) {
        is ClientMessage.Subscribe -> {
            val all = data.items[m.threadId].orEmpty()
            val after = m.afterSeq
            val reply = if (after != null) {
                ServerMessage.Transcript(null, m.threadId, false, seqOf(m.threadId), all.filter { it.seq > after }, false)
            } else {
                ServerMessage.Transcript(null, m.threadId, true, seqOf(m.threadId), all, false)
            }
            deliver(reply)
            // The chart still being written goes on once someone looks.
            val viz = data.vizStream?.first
            if (viz != null && !vizRunning && data.items[m.threadId].orEmpty().any { it.id == viz }) {
                vizRunning = true
                later(m.threadId, 800) { streamViz(m.threadId) }
            }
            reply
        }
        is ClientMessage.TranscriptBefore -> ServerMessage.TranscriptPage(null, m.threadId, emptyList(), false)
        is ClientMessage.Settings -> ServerMessage.Settings(null, sessionApprovals = true, defaultAgent = "claude-code",
            defaultModel = "claude-opus-5-5", defaultEffort = "high", followUp = "steer")
        is ClientMessage.Send -> {
            val t = thread(m.threadId) ?: throw RequestFailed("That thread isn't here any more.", "not_found")
            // Files that went up first: mentioned after the words, as a computer does.
            val text = uploads.mentioning(m.text, m.files)
            if (t.runState == dev.trek.mobile.proto.RunState.WORKING && m.mode == "queue") {
                update(t.id) { it.copy(queued = it.queued + Queued(text, images = m.images.size)) }
            } else {
                val sent = data.user(text, System.currentTimeMillis(), images = m.images.size)
                uploads.keep(sent.id, m.images)
                append(t.id, sent)
                if (t.runState != dev.trek.mobile.proto.RunState.WORKING) {
                    working(t.id, "Thinking")
                    respond(t.id, text)
                }
            }
            ack(t.id)
        }
        is ClientMessage.Interrupt -> {
            turns.remove(m.threadId)?.forEach { it.cancel() }
            vizRunning = false
            append(m.threadId, data.notice("Interrupted"))
            update(m.threadId) { it.copy(run_state = "idle", activity = null, working_since = null) }
            ack(m.threadId)
        }
        is ClientMessage.NewThread -> newThread(m)
        is ClientMessage.CardActionRequest -> {
            cards.act(m)
            ack(m.threadId)
        }
        is ClientMessage.Answer -> answerRequest(m)
        is ClientMessage.UploadPart -> uploads.take(m)
        is ClientMessage.Attachment -> uploads.attachment(m)
        is ClientMessage.Usage -> reads.usage()
        is ClientMessage.Search -> reads.search(m.query)
        is ClientMessage.SubAgent ->
            reads.reply("sub_agent", subAgents.log(m.threadId, m.callId) ?: throw RequestFailed("No such sub-agent", "not_found"))
        is ClientMessage.SubAgentAction -> {
            val log = subAgents.act(m.threadId, m.callId, m.action, m.text)
            if (m.action == "stop") subAgentStopped(m.threadId, m.callId, log.link)
            reads.reply("sub_agent", log)
        }
        is ClientMessage.Basecamp -> reads.basecamp(m.range)
        is ClientMessage.Notes -> reads.notes()
        is ClientMessage.GetNote -> reads.note(m.noteId)
        is ClientMessage.CreateNote -> reads.create(m.body)
        is ClientMessage.SaveNote -> reads.save(m.noteId, m.body, m.modified)
        is ClientMessage.DeleteNote -> {
            reads.delete(m.noteId)
            ack(null)
        }
        is ClientMessage.SetPrefs -> {
            val t = thread(m.threadId) ?: throw RequestFailed("That thread isn't here any more.", "not_found")
            if (m.access == "full-access") throw RequestFailed("Full access is locked on $name.", "bad_request")
            val agent = data.agents.firstOrNull { it.key == (m.agent ?: t.agent.key) }
            val model = agent?.models?.firstOrNull { it.id == m.model }
            update(t.id) {
                it.copy(
                    agent = agent?.let { a -> dev.trek.mobile.proto.AgentRef(a.key, a.name, a.logo) } ?: it.agent,
                    model = m.model ?: it.model,
                    model_label = model?.label ?: it.model_label,
                    effort = m.effort ?: it.effort,
                    effort_label = m.effort?.let { e -> dev.trek.mobile.proto.effortLabel(e) } ?: it.effort_label,
                    access = m.access ?: it.access,
                    plan = m.plan ?: it.plan,
                )
            }
            ack(t.id)
        }
        is HomeMessage.Act -> act(m.threadId, m.action)
        is HomeMessage.UseReset -> {
            reads.useReset(m.creditId)
            ack(null)
        }
        is NoteAssetRequest -> reads.noteAsset(m)
        is AddNoteImage -> reads.addNoteImage(m)
        is NoteFileRequest -> throw RequestFailed("That file isn't on the computer any more", "not_found")
        is dev.trek.mobile.proto.MediaRequest -> DemoMedia.answer(m)
        else -> integrations.answer(m) ?: throw RequestFailed("The demo doesn't do that. Pair with a computer to try it.", "bad_request")
    }

    /** One of an agent's own sub-agents was stopped: its row and its parent's at-work card say so. */
    private fun subAgentStopped(tid: String, call: String, link: dev.trek.mobile.proto.SubAgentLink) {
        data.items[tid]?.firstOrNull { it.kind == "tool" && it.call_id == call }?.let {
            replace(tid, it.copy(status = "failed", sub_agent = link, output = "Stopped by the user."))
        }
        update(tid) { t -> t.copy(sub_agents = t.sub_agents?.map { if (it.call_id == call) it.copy(state = "stopped") else it }) }
    }

    private fun act(tid: String, action: ThreadAction): ServerMessage {
        val t = thread(tid) ?: throw RequestFailed("That thread isn't here any more.", "not_found")
        when (action) {
            is ThreadAction.Rename -> update(tid) { it.copy(title = action.title) }
            is ThreadAction.Snooze -> {
                val now = ZonedDateTime.now()
                fun morning(days: Long) = now.plusDays(days).with(LocalTime.of(9, 0)).toInstant().toEpochMilli()
                val at = when (action.preset) {
                    SnoozePreset.HOUR -> now.plusHours(1).toInstant().toEpochMilli()
                    SnoozePreset.THREE_HOURS -> now.plusHours(3).toInstant().toEpochMilli()
                    SnoozePreset.TOMORROW -> morning(1)
                    SnoozePreset.NEXT_WEEK -> morning(7)
                    null -> action.until ?: 0
                }
                if (at <= System.currentTimeMillis()) throw RequestFailed("That time has passed", "bad_request")
                update(tid) { it.copy(snoozed_until = at, section = "snoozed", pinned = false) }
            }
            is ThreadAction.Delete -> {
                val kids = data.threads.filter { it.parent_id == tid }
                if (!action.confirmed) throw RequestFailed(deleteWords(t, kids.size), "conflict")
                for (gone in listOf(tid) + kids.map { it.id }) {
                    turns.remove(gone)?.forEach { it.cancel() }
                    data.threads.removeAll { it.id == gone }
                    data.items.remove(gone)
                    deliver(ServerMessage.ThreadRemoved(gone))
                }
            }
            ThreadAction.Pin -> update(tid) { it.copy(pinned = true, section = "pinned") }
            ThreadAction.Unpin, ThreadAction.Unsettle -> update(tid) { it.copy(pinned = false, section = "inbox") }
            ThreadAction.Settle, ThreadAction.Archive -> update(tid) { it.copy(pinned = false, section = "settled") }
            ThreadAction.Wake -> update(tid) { it.copy(snoozed_until = null, section = if (it.section == "snoozed") "inbox" else it.section) }
            ThreadAction.MarkUnread -> update(tid) { it.copy(unseen = true) }
            ThreadAction.RegenerateTitle -> BETTER_TITLES[tid]?.let { title -> later(tid, 1_200) { update(tid) { it.copy(title = title) } } }
            else -> Unit
        }
        return ack(tid)
    }

    /** What a computer says goes with a thread, before it's deleted. */
    private fun deleteWords(t: ThreadSummary, kids: Int): String = listOfNotNull(
        if (t.worktree) "The thread and its transcript are deleted from Trek, and its worktree with them. This can't be undone."
        else "The thread and its transcript are deleted from Trek. This can't be undone.",
        when (kids) { 0 -> null; 1 -> "Its sub-agent is deleted with it."; else -> "Its $kids sub-agents are deleted with it." },
        if (t.worktree) "2 uncommitted changes in the worktree would be lost." else null,
        if (t.worktree) "${t.branch ?: "Its branch"} keeps its 2 commits that main doesn't have." else null,
    ).joinToString(" ")

    private fun ack(threadId: String?) = ServerMessage.Ack(null, threadId, null, JsonObject(emptyMap()))

    private fun newThread(m: ClientMessage.NewThread): ServerMessage {
        val text = uploads.mentioning(m.text, m.files)
        fun said(at: Long) = data.user(text, at, images = m.images.size).also { uploads.keep(it.id, m.images) }
        if (m.study != null) {
            val t = study.start("t-study-${++made}", m, System.currentTimeMillis())
            data.threads.add(0, t)
            deliver(ServerMessage.Thread(t))
            append(t.id, said(t.updated_at))
            respond(t.id, text)
            return ack(t.id)
        }
        val id = "t-new-${++made}"
        val agent = data.agents.firstOrNull { it.key == m.agent } ?: data.agents[0]
        val model = m.model ?: agent.default_model
        val now = System.currentTimeMillis()
        val title = m.text.lineSequence().first().trim().let { if (it.length > 60) it.take(57).trimEnd() + "…" else it }
        val t = ThreadSummary(
            id = id, title = title, project = data.ref(m.projectId), agent = data.agentRef(agent.key), model = model,
            model_label = data.modelLabel(agent.key, model), run_state = "working", section = "working",
            branch = data.projects.firstOrNull { it.id == m.projectId }?.branch, worktree = m.worktree,
            activity = "Thinking", working_since = now, updated_at = now, effort = m.effort ?: "high", effort_label = effortLabel(m.effort ?: "high"),
            access = m.access ?: "auto-accept-edits", plan = m.plan,
        )
        data.threads.add(0, t)
        deliver(ServerMessage.Thread(t))
        append(id, said(now))
        respond(id, text)
        return ack(id)
    }

    private fun answerRequest(m: ClientMessage.Answer): ServerMessage {
        val list = data.items[m.threadId] ?: throw RequestFailed("That thread isn't here any more.", "not_found")
        val item = list.firstOrNull { it.isPendingRequest && it.request_id == m.requestId }
            ?: throw RequestFailed("That request was already answered.", "conflict")
        var allowed = true
        val answered = when (val r = m.response) {
            is AnswerResponse.Approval -> {
                allowed = r.decision != "deny"
                item.copy(state = when (r.decision) { "allow_for_session" -> "allowed_for_session"; "deny" -> "denied"; else -> "allowed" })
            }
            is AnswerResponse.Questions -> item.copy(state = "answered", answers = r.answers)
            is AnswerResponse.Plan -> {
                allowed = r.approve
                item.copy(state = if (r.approve) "approved" else "rejected")
            }
        }
        replace(m.threadId, answered)
        val tid = m.threadId
        // A sub-agent answered: its parent no longer waits on the user.
        data.threads.firstOrNull { it.id == tid }?.parent_id?.let { parent ->
            update(parent) { p ->
                p.copy(
                    needs = null, needs_thread = null, section = "working",
                    sub_agents = p.sub_agents?.map { if (it.thread_id == tid) it.copy(state = "running") else it },
                )
            }
            data.items[parent].orEmpty().firstOrNull { it.sub_agent?.thread_id == tid }?.let { row ->
                replace(parent, row.copy(status = "running", sub_agent = row.sub_agent?.copy(state = "running", detail = "Running cargo bench")))
            }
        }
        working(tid, if (allowed) "Running" else "Thinking")
        when {
            item.kind == "approval" && allowed -> {
                val run = data.tool("command", "Run", item.detail.orEmpty(), "running")
                append(tid, run)
                if (tid == "t-profile-bench") later(tid, 2_200) {
                    replace(tid, run.copy(status = "done", output = "transcript_scroll/3000  time: [11.8 ms 12.1 ms 12.5 ms]"))
                    finish(tid, "Scrolling 3,000 items takes **12.1 ms** a frame, over the 8.3 ms a 120 Hz screen allows. Most of it is text layout in `thread_view.rs`.", 41)
                } else later(tid, 2_200) {
                    replace(tid, run.copy(status = "done", output = "Applying 0042_add_streak_days… done\n42 applied\n0 pending"))
                    finish(tid, "Migration **0042** is applied. `streak_days` is filled for all 18,204 users, and the user model reads it:\n\n- `User::streak_days` is an `i32`, 0 for a user with no activity\n- 3 new tests cover a gap, a first day and today\n\nNothing else in the database changed.", 214)
                }
            }
            item.kind == "question" -> {
                val picked = (m.response as AnswerResponse.Questions).answers.firstOrNull()?.answer.orEmpty()
                respond(tid, picked.ifEmpty { "your answer" }, after = "Going with **$picked**.")
            }
            item.kind == "plan" && allowed -> respond(tid, "the plan", after = "Starting on step 1: `SettingsV2` with its two groups.")
            else -> later(tid, 1_200) {
                finish(tid, "Understood — I won't do that. I'll stop here; tell me how you'd like to go on.", 4)
            }
        }
        return ack(tid)
    }

    /** The visualizations thread's last answer arrives a few characters at a time, its chart drawing in as it comes. */
    private fun streamViz(tid: String) {
        val (iid, rest) = data.vizStream ?: return
        val item = data.items[tid]?.firstOrNull { it.id == iid } ?: return
        if (rest.isEmpty()) return
        val text = item.text.orEmpty() + rest.removeAt(0)
        val done = rest.isEmpty()
        replace(tid, item.copy(text = text, streaming = !done))
        if (done) {
            data.vizStream = null
            append(tid, data.turnEnd(9, System.currentTimeMillis()))
            turns.remove(tid)
            update(tid) { it.copy(run_state = "idle", activity = null, working_since = null) }
        } else {
            later(tid, 90) { streamViz(tid) }
        }
    }

    /** A short turn: a thought, a look around, then an answer. */
    private fun respond(tid: String, text: String, after: String? = null) {
        study.reply(tid)?.let { tutor -> return later(tid, 1_600) { finish(tid, tutor, 3) } }
        later(tid, 1_000) {
            append(tid, data.reasoning("The user wants: ${text.take(80)}. Let me look at the relevant code first."))
            update(tid) { it.copy(activity = "Reading files") }
        }
        later(tid, 2_000) {
            val word = text.split(' ').firstOrNull { it.length > 3 }?.trim('.', ',', '?', '!') ?: "todo"
            append(tid, data.tool("search", "Search", "\"$word\" in src/"))
            append(tid, data.tool("read", "Read", "src/lib.rs"))
        }
        later(tid, 3_600) {
            val reply = (after?.let { "$it\n\n" } ?: "") +
                "I've read through `src/lib.rs` and the change is small:\n\n- Keep the public API as it is\n- Move the check into the helper\n- Add a test for the edge case\n\nI'll make the edit now and run the tests."
            finish(tid, reply, 4)
        }
    }

    private fun finish(tid: String, text: String, took: Int) {
        append(tid, data.assistant(text))
        append(tid, data.turnEnd(took, System.currentTimeMillis()))
        turns.remove(tid)
        update(tid) {
            it.copy(
                run_state = "idle", activity = null, working_since = null, needs = null, unseen = true,
                section = if (it.section == "working") "inbox" else it.section,
            )
        }
    }

    private fun working(tid: String, activity: String) {
        update(tid) {
            it.copy(
                run_state = "working", needs = null, activity = activity, working_since = System.currentTimeMillis(),
                section = if (it.pinned) "pinned" else "working",
            )
        }
    }

    /** Runs `step` on the demo's lock after `ms`, unless the thread's turn is stopped first. */
    private fun later(tid: String, ms: Long, step: () -> Unit) {
        val job = scope.launch {
            delay(ms)
            synchronized(lock) { if (started) step() }
        }
        turns.getOrPut(tid) { mutableListOf() }.add(job)
    }

    private fun thread(id: String): ThreadSummary? = data.threads.firstOrNull { it.id == id }

    private fun seqOf(tid: String): Long = data.items[tid].orEmpty().maxOfOrNull { it.seq } ?: 0

    private fun append(tid: String, item: Item) {
        val placed = item.copy(seq = data.nextSeq())
        data.items.getOrPut(tid) { mutableListOf() }.add(placed)
        deliver(ServerMessage.ItemUpdate(tid, placed))
        update(tid) { it.copy(updated_at = System.currentTimeMillis()) }
    }

    /** A changed item keeps its place and id, with a newer seq. */
    private fun replace(tid: String, item: Item) {
        val list = data.items[tid] ?: return
        val i = list.indexOfFirst { it.id == item.id }
        if (i < 0) return
        val placed = item.copy(seq = data.nextSeq())
        list[i] = placed
        deliver(ServerMessage.ItemUpdate(tid, placed))
    }

    private fun update(tid: String, change: (ThreadSummary) -> ThreadSummary) {
        val i = data.threads.indexOfFirst { it.id == tid }
        if (i < 0) return
        data.threads[i] = change(data.threads[i])
        // A sub-agent's row is no list's: it goes as an unlisted row.
        val t = data.threads[i]
        deliver(if (t.parent_id == null) ServerMessage.Thread(t) else ServerMessage.Unlisted(t))
    }

    private fun deliver(m: ServerMessage) = listener.onMessage(m)

    companion object {
        const val ID = "demo-mac"
        const val NAME = "Sam’s MacBook Pro"
        const val ADDRESS = "demo"

        /** A second demo computer, on Windows, with the same threads (`-TrekDemoPC` on the iPhone). */
        const val PC = "demo-pc"
        const val PC_NAME = "Studio PC"
        val FEATURES = listOf(
            "queue_action", "consult", "search", "sub_agents", "sub_agent_view", "snooze", "mark_unread", "delete", "regenerate_title", "bots", "study",
            "card_actions", "uploads", "attachment", "basecamp_v2", "use_reset", "media", "note_images", "note_files",
        )

        private val BETTER_TITLES = mapOf(
            "t-flaky" to "Add streak days to users", "t-ratelimit" to "Rate-limit logins per IP and account",
            "t-worktree" to "What the worktree cleanup deletes", "t-glass" to "Liquid Glass tab bar over the map",
        )
    }
}
