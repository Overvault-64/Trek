package dev.trek.mobile.demo

import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.AgentRef
import dev.trek.mobile.proto.Item
import dev.trek.mobile.proto.SubAgentLink
import dev.trek.mobile.proto.SubAgentView
import dev.trek.mobile.proto.wireJson

/**
 * The demo computer's own sub-agents of its agents (Claude Code's Task, Codex's agents), as it
 * answers `sub_agent` and `sub_agent_action`: each shows a few more steps every time it's asked
 * while it works. Claude Code's stop but take no message; Codex's take both; a finished one shows
 * its answer. Their rows in the transcripts carry the same thread and call ids.
 */
internal class DemoSubAgents(private val now: Long) {
    /** One of an agent's own: what it's told, its steps ([Step.at] seconds after the first ask), its answer once done. */
    private class Own(
        val thread: String, val call: String, val link: SubAgentLink, val prompt: String,
        val steps: List<Step>, val answer: String?, val stops: Boolean, val messages: Boolean,
    )

    private class Step(val at: Double, val item: Item)

    /** What happened to one since it was first asked about: messages it was sent, and a stop. */
    private class Run(val started: Long, val extra: MutableList<Step> = mutableListOf(), var stoppedAt: Double? = null)

    private val runs = mutableMapOf<String, Run>()

    private val claude = AgentRef("claude-code", "Claude Code", "claude-code")
    private val codex = AgentRef("codex", "Codex", "codex")

    private var made = 0
    private fun tool(tool: String, title: String, detail: String, status: String = "done", out: String = "") =
        Item(id = "", kind = "tool", call_id = "call-${++made}", tool = tool, title = title, detail = detail, status = status, output = out)

    private fun said(text: String) = Item(id = "", kind = "assistant", text = text)

    private val own = listOf(
        Own(
            "t-inbox", "toolu-scout",
            SubAgentLink(claude, "Find every place that reads snoozed_until", "Searching for snoozed_until · 4 steps", "running", since = now - 40_000),
            "Find every place in crates/ that reads `snoozed_until` or decides a thread's section. List each with its file and line, and say which of them would still hide a snoozed thread that needs the user.",
            listOf(
                Step(0.0, said("I'll search for the field first, then for the functions that pick a section.")),
                Step(0.0, tool("search", "Search", "\"snoozed_until\" in crates/", out = "crates/trek-core/src/store.rs:412\ncrates/trek-core/src/store.rs:977\ncrates/trek-app/src/sidebar.rs:1208\ncrates/trek-app/src/remote.rs:2290")),
                Step(0.0, tool("read", "Read", "crates/trek-core/src/store.rs", out = "pub fn own_section(&self, now: i64) -> Option<Section> {\n    if self.snoozed_until.is_some_and(|t| t > now) {\n        return Some(Section::Snoozed);\n    }\n    …")),
                Step(3.0, tool("read", "Read", "crates/trek-app/src/sidebar.rs")),
                Step(6.0, said("`own_section` checks the snooze before `needs_you()`: that's the one that hides it. The sidebar and the phone server both call it, so fixing it there covers both.")),
                Step(9.0, tool("search", "Search", "\"own_section(\" in crates/", out = "11 matches in 6 files")),
                Step(13.0, tool("read", "Read", "crates/trek-app/src/remote/basecamp.rs", "running")),
            ),
            answer = null, stops = true, messages = false,
        ),
        Own(
            "t-inbox", "toolu-copy",
            SubAgentLink(claude, "Check the sidebar's empty state copy", "Done · 6 steps", "done", took_secs = 48),
            "Read the sidebar's empty states and say whether each still reads right once snoozed threads can come back by themselves.",
            listOf(
                Step(0.0, tool("search", "Search", "\"Nothing here\" in crates/trek-app/src/")),
                Step(0.0, tool("read", "Read", "crates/trek-app/src/sidebar.rs")),
                Step(0.0, tool("read", "Read", "crates/trek-app/src/basecamp.rs")),
                Step(0.0, said("Two of the three empty states still read right.")),
            ),
            answer = "Two of the three empty states read right as they are. **Snoozed** says “Nothing snoozed”, which stays true. The **Inbox**'s “You're all caught up” should become “You're all caught up. Snoozed threads come back here when they need you.”",
            stops = false, messages = false,
        ),
        Own(
            "t-profile", "agent-layout",
            SubAgentLink(codex, "layout timer", "Running cargo bench -p trek-app · 3 steps", "running", since = now - 70_000),
            "Time how long laying out one transcript row takes, by kind, on the 3,000-item fixture. Change nothing; report the slowest kinds with their median and p95.",
            listOf(
                Step(0.0, tool("read", "Read", "crates/trek-app/benches/transcript_scroll.rs")),
                Step(0.0, tool("command", "Run command", "cargo bench -p trek-app --bench transcript_scroll -- --list", out = "transcript_scroll/layout_row\ntranscript_scroll/scroll_page")),
                Step(4.0, tool("command", "Run command", "cargo bench -p trek-app --bench transcript_scroll layout_row", "running")),
            ),
            answer = null, stops = true, messages = true,
        ),
        Own(
            "t-ratelimit", "agent-counters",
            SubAgentLink(codex, "counter scout", "Done · 3 steps", "done", took_secs = 31),
            "Find where the service keeps counters or caches today, so the rate limiter can live with them.",
            listOf(
                Step(0.0, tool("search", "Search", "\"redis\" in src/", out = "src/cache.rs:3\nsrc/state.rs:18")),
                Step(0.0, tool("read", "Read", "src/cache.rs")),
                Step(0.0, said("There's a Redis pool in `AppState` already, used for session caching.")),
            ),
            answer = "Redis is already in: `AppState::cache` holds a pool (src/state.rs:18) used for sessions. A counter keyed by IP and by account with a 60 s expiry fits next to it, with no new dependency.",
            stops = false, messages = false,
        ),
    )

    private fun live(state: String) = state == "running" || state == "needs_you"

    /** What [call] of [tid] has done by [at], as a computer's `sub_agent` says it; null for none. */
    fun log(tid: String, call: String, at: Long = System.currentTimeMillis()): SubAgentView? {
        val o = own.firstOrNull { it.thread == tid && it.call == call } ?: return null
        val run = runs.getOrPut("$tid/$call") { Run(at) }
        val stopped = run.stoppedAt != null
        val elapsed = run.stoppedAt ?: ((at - run.started) / 1000.0)
        var link = o.link
        var shown = (o.steps + run.extra).filter { !live(link.state) || it.at <= elapsed }.sortedBy { it.at }.map { it.item }
        if (stopped) {
            link = link.copy(state = "stopped", detail = "Stopped", took_secs = link.since?.let { ((at - it) / 1000).toInt() })
            // What was running ended with it.
            shown = shown.map { if (it.kind == "tool" && it.status == "running") it.copy(status = "failed") else it }
        } else if (live(link.state)) {
            val calls = shown.count { it.kind == "tool" }
            link = link.copy(detail = "${shown.lastOrNull()?.let(::words) ?: "Working"} · $calls step${if (calls == 1) "" else "s"}")
        }
        val items = shown.mapIndexed { n, it -> wireJson.encodeToJsonElement(Item.serializer(), it.copy(id = "s$n", seq = n.toLong())) }
        val isLive = live(link.state)
        return SubAgentView(
            thread_id = tid, call_id = call, link = link, prompt = o.prompt, items = items,
            answer = if (isLive) null else if (stopped) "Stopped by the user." else o.answer,
            can_stop = isLive && o.stops, can_message = isLive && o.messages,
            no_message = if (o.messages) null else "${link.agent?.name ?: "Its agent"} doesn't take messages for its sub-agents while they run. Write to the thread, and its agent can pass it on.",
        )
    }

    /** A step in the words the row's detail line uses. */
    private fun words(i: Item): String? = if (i.kind != "tool") null
    else if (i.title == "Run command") "Running ${i.detail.orEmpty().split(" ").take(3).joinToString(" ")}"
    else "${i.title} ${i.detail.orEmpty().substringAfterLast('/')}"

    /** `sub_agent_action`: where it stands after, or the computer's refusal as a [RequestFailed]. */
    fun act(tid: String, call: String, action: String, text: String?, at: Long = System.currentTimeMillis()): SubAgentView {
        val o = own.firstOrNull { it.thread == tid && it.call == call } ?: throw RequestFailed("No such sub-agent", "not_found")
        val before = log(tid, call, at) ?: throw RequestFailed("No such sub-agent", "not_found")
        if (!live(before.link.state)) throw RequestFailed("It has already finished.", "bad_request")
        val run = runs.getValue("$tid/$call")
        val elapsed = (at - run.started) / 1000.0
        when (action) {
            "stop" -> {
                if (!o.stops) throw RequestFailed("${o.link.agent?.name} doesn't let Trek stop its sub-agents.", "bad_request")
                run.stoppedAt = elapsed
            }
            "message" -> {
                if (!o.messages) throw RequestFailed(before.no_message ?: "It takes no messages.", "bad_request")
                val words = text.orEmpty().trim()
                if (words.isEmpty()) throw RequestFailed("Write something to send.", "bad_request")
                run.extra += Step(elapsed, Item(id = "", kind = "user", text = words))
                run.extra += Step(elapsed + 1.5, said("Got it: I'll take that into account and say so in my report."))
            }
            else -> throw RequestFailed("The demo doesn't do that.", "bad_request")
        }
        return log(tid, call, at) ?: throw RequestFailed("No such sub-agent", "not_found")
    }
}
