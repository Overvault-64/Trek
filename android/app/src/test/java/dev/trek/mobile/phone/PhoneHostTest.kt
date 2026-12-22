package dev.trek.mobile.phone

import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.net.TrekConnection
import dev.trek.mobile.proto.AgentOption
import dev.trek.mobile.proto.AgentRef
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.HomeMessage
import dev.trek.mobile.proto.Item
import dev.trek.mobile.proto.ModelOption
import dev.trek.mobile.proto.NoteReply
import dev.trek.mobile.proto.NotesReply
import dev.trek.mobile.proto.ServerMessage
import dev.trek.mobile.proto.ThreadAction
import dev.trek.mobile.proto.ThreadSummary
import dev.trek.mobile.proto.wireJson
import java.io.File
import java.nio.file.Files
import java.util.concurrent.CopyOnWriteArrayList
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.cancel
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test

/** The phone's own threads: the iPhone's PhoneHostTests, without its on-device model and pictures. */
class PhoneHostTest {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private val agent = PhoneAgents.anthropicAgent()

    @After fun stop() = scope.cancel()

    /** Answers from a script (one a call, the last repeated), and keeps what it was asked. */
    private class Scripted(@Volatile var rounds: List<List<PhoneEvent>>, private val failure: Exception? = null) : PhoneProvider {
        val asked = CopyOnWriteArrayList<PhoneAsk>()
        override fun answer(ask: PhoneAsk): Flow<PhoneEvent> = flow {
            asked += ask
            for (e in rounds[minOf(asked.size, rounds.size) - 1]) emit(e)
            failure?.let { throw it }
        }
    }

    /** Each answer waits until it's let go, so messages can arrive while it runs. */
    private class Gate : PhoneProvider {
        val asked = CopyOnWriteArrayList<PhoneAsk>()
        private val open = Channel<Unit>(Channel.UNLIMITED)
        override fun answer(ask: PhoneAsk): Flow<PhoneEvent> = flow {
            asked += ask
            emit(PhoneEvent.Text("Answer ${asked.size}"))
            open.receive()
            emit(PhoneEvent.Done(null))
        }
        fun release() { open.trySend(Unit) }
    }

    private fun hello() = Scripted(listOf(listOf(
        PhoneEvent.Reasoning("Let me see."), PhoneEvent.Text("Hello"), PhoneEvent.Text(" there."), PhoneEvent.Done(HELLO, 10, 3),
    )))

    private inner class Harness(
        val provider: PhoneProvider = hello(),
        val root: File = File(Files.createTempDirectory("phone").toFile(), "PhoneThreads"),
    ) : PhoneAnswers {
        @Volatile var agents = listOf(agent)
        @Volatile var given = PhoneTools.ALL
        @Volatile var recipient: (String) -> String = { it }
        @Volatile var mayShare: (String) -> Boolean = { true }
        @Volatile var runner: (PhoneToolCall, Int) -> ToolAnswer = { _, _ -> ToolAnswer("page", false) }
        val heard = CopyOnWriteArrayList<ServerMessage>()
        val scripted get() = provider as Scripted

        suspend fun act(tid: String, action: ThreadAction) = host.request(HomeMessage.Act(tid, action), 5_000)

        override fun agents() = agents
        override fun provider(agent: String): PhoneProvider? = provider
        override fun recipient(agent: String) = recipient.invoke(agent)
        override fun mayShare(agent: String) = mayShare.invoke(agent)
        override fun tools() = given
        override suspend fun run(call: PhoneToolCall, limit: Int) = runner(call, limit)

        val host = PhoneHost(PhoneStore(root), scope, object : TrekConnection.Listener {
            override fun onMessage(message: ServerMessage) { heard += message }
        }, this, streamInterval = 0).also { it.start() }

        suspend fun until(what: String, ok: () -> Boolean) {
            repeat(1_000) { if (ok()) return; delay(5) }
            fail("never heard: $what")
        }

        fun row(tid: String): ThreadSummary? = heard.filterIsInstance<ServerMessage.Thread>().lastOrNull { it.thread.id == tid }?.thread
        fun rows(): List<ThreadSummary> = heard.filterIsInstance<ServerMessage.Thread>().map { it.thread }
        suspend fun idle(tid: String) = until("idle") { row(tid)?.run_state == "idle" }

        suspend fun snapshot(): List<ThreadSummary> {
            until("snapshot") { heard.any { it is ServerMessage.Snapshot } }
            return heard.filterIsInstance<ServerMessage.Snapshot>().last().threads
        }

        suspend fun items(tid: String): List<Item> = (host.request(ClientMessage.Subscribe(tid)) as ServerMessage.Transcript).items
        suspend fun said(tid: String) = items(tid).filter { it.kind == "user" || it.kind == "assistant" }.map { it.text }

        /** Starts a thread, its answer still coming. */
        suspend fun begin(text: String, model: String? = "claude-sonnet-5-5"): String =
            (host.request(ClientMessage.NewThread("", agent.key, model, text, false)) as ServerMessage.Ack).threadId!!

        suspend fun start(text: String): String = begin(text).also { idle(it) }
        suspend fun send(tid: String, text: String, mode: String? = null) = host.request(ClientMessage.Send(tid, text, mode))
        suspend fun writing(tid: String) = until("writing") { rows().any { it.id == tid && it.activity == "Writing" } }
        fun saved(tid: String) = File(File(root, tid), "thread.json").readText()
    }

    private suspend fun refused(work: suspend () -> Unit): RequestFailed {
        try { work() } catch (e: RequestFailed) { return e }
        throw AssertionError("it wasn't refused")
    }

    @Test fun aThreadStreamsItsAnswerAndEndsTheTurn() = runBlocking {
        val h = Harness()
        val tid = h.start("explain closures in swift please")
        val row = h.row(tid)!!
        assertEquals("Explain closures in swift please", row.title)
        assertEquals(listOf("direct:anthropic", "claude-sonnet-5-5", "Sonnet 5.5"), listOf(row.agent.key, row.model, row.model_label))
        assertTrue("it says it's at work while it answers", h.rows().any { it.id == tid && it.run_state == "working" })
        val items = h.items(tid)
        assertEquals(listOf("user", "reasoning", "assistant", "turn_end"), items.map { it.kind })
        assertEquals(listOf("explain closures in swift please", "Let me see.", "Hello there."), items.take(3).map { it.text })
        assertNotEquals(true, items[2].streaming)
        assertEquals("seqs only rise", items.map { it.seq }.sorted(), items.map { it.seq })
    }

    @Test fun threadsOutliveTheAppAndTheNextTurnSendsTheAnswerBackAsItCame() = runBlocking {
        val first = Harness()
        val tid = first.start("hi")
        first.host.stop()

        val again = Harness(root = first.root)
        assertEquals(listOf(tid), again.snapshot().map { it.id })
        again.send(tid, "and again")
        again.idle(tid)
        val asked = again.scripted.asked.last().messages
        assertEquals(listOf(PhoneMessage.Role.USER, PhoneMessage.Role.ASSISTANT, PhoneMessage.Role.USER), asked.map { it.role })
        assertEquals("Anthropic's blocks go back unchanged", HELLO, asked[1].raw)
        assertEquals("and again", asked[2].text)
        assertEquals("reasoning goes back with its round", "Let me see.", asked[1].reasoning)
    }

    @Test fun deletingAsksFirstThenTakesItOffThePhone() = runBlocking {
        val h = Harness()
        val tid = h.start("hi")
        assertEquals("conflict", refused { h.act(tid, ThreadAction.Delete(confirmed = false)) }.code)
        h.act(tid, ThreadAction.Delete(confirmed = true))
        assertTrue(h.heard.any { it == ServerMessage.ThreadRemoved(tid) })
        assertFalse(File(h.root, tid).exists())
        assertEquals(emptyList<ThreadSummary>(), Harness(root = h.root).snapshot())
    }

    @Test fun theMenuMovesAndRenamesAThread() = runBlocking {
        val h = Harness()
        val tid = h.start("hi")
        suspend fun after(action: ThreadAction): Pair<String?, Boolean?> { h.act(tid, action); return Harness(root = h.root).snapshot().first().let { it.section to it.pinned } }
        assertEquals("pinned" to true, after(ThreadAction.Pin))
        assertEquals("settled" to false, after(ThreadAction.Settle))
        assertEquals("inbox" to false, after(ThreadAction.Unsettle))
        assertEquals("settled" to false, after(ThreadAction.Archive))
        h.act(tid, ThreadAction.Rename("Another name"))
        assertEquals("Another name", Harness(root = h.root).snapshot().first().title)
        assertEquals("not_found", refused { h.act("p-gone", ThreadAction.Pin) }.code)
    }

    @Test fun aTurnTheAppWasEndedInSaysSoWhenItOpensAgain() = runBlocking {
        val root = File(Files.createTempDirectory("phone").toFile(), "PhoneThreads")
        PhoneStore(root).save(PhoneThread(
            ThreadSummary("p-1", "Cut off", agent = AgentRef(agent.key, agent.name), run_state = "working", section = "working", activity = "Writing", working_since = 1, updated_at = 1),
            listOf(Item("i1", 1, kind = "user", text = "hi"), Item("i2", 2, kind = "assistant", text = "Hel", streaming = true)), seq = 2, counter = 2,
        ))
        val h = Harness(root = root)
        assertEquals("idle", h.snapshot().first().run_state)
        val items = h.items("p-1")
        assertTrue(items.any { it.kind == "assistant" && it.text == "Hel" && it.streaming != true })
        assertTrue(items.any { it.kind == "error" && it.text == "Stopped when Trek closed." })
    }

    @Test fun aProviderFailureIsSaidInTheThread() = runBlocking {
        val h = Harness(Scripted(listOf(emptyList()), PhoneProviderError("Anthropic refused the API key.")))
        val tid = h.begin("hi")
        h.until("failed") { h.row(tid)?.run_state == "failed" }
        assertTrue(h.items(tid).any { it.kind == "error" && it.text == "Anthropic refused the API key." })
    }

    @Test fun notesAreKeptOnThePhone() = runBlocking {
        val h = Harness()
        val note = (h.host.request(ClientMessage.CreateNote("# Groceries\n- milk")) as ServerMessage.Reply).read<NoteReply>().note
        assertEquals("Groceries", note.title)
        val again = Harness(root = h.root)
        assertEquals(listOf(note.id), (again.host.request(ClientMessage.Notes) as ServerMessage.Reply).read<NotesReply>().notes.map { it.id })
        // Saved from a copy that has since changed: it's asked about, not written over.
        again.host.request(ClientMessage.SaveNote(note.id, "# Shopping", note.modified))
        assertEquals("conflict", refused { again.host.request(ClientMessage.SaveNote(note.id, "# Old", note.modified)) }.code)
    }

    @Test fun retryAsksAgainWithAnotherModelAndUndoGivesTheMessageBack() = runBlocking {
        val h = Harness()
        val tid = h.start("hi")
        h.host.retry(tid, h.items(tid).last().id, "claude-haiku-5-5")
        h.until("retried") { h.scripted.asked.size == 2 && h.row(tid)?.run_state == "idle" }
        assertEquals("claude-haiku-5-5", h.row(tid)?.model)
        assertTrue(h.heard.any { it == ServerMessage.TranscriptReset(tid) })
        assertEquals("the answer that was there isn't sent again", listOf("hi"), h.scripted.asked[1].messages.map { it.text })
        assertEquals(1, h.items(tid).count { it.kind == "user" })

        assertEquals("hi", h.host.undo(tid, h.items(tid).last().id))
        assertEquals(emptyList<Item>(), h.items(tid))
        val saved = wireJson.decodeFromString<PhoneThread>(h.saved(tid))
        assertTrue("nothing of the turn is left in the file", saved.items.isEmpty() && saved.raw.isEmpty() && saved.rounds.isEmpty())
    }

    @Test fun aForkCarriesTheConversationSoFar() = runBlocking {
        val h = Harness()
        val tid = h.start("hi")
        val items = h.items(tid)
        val (fork, words) = h.host.fork(tid, items.last().id)
        assertNotEquals(tid, fork)
        assertNull(words)
        assertEquals(items.map { it.id }, h.items(fork).map { it.id })
        // From a message: what came before it, and its words.
        val (before, message) = h.host.fork(tid, items.first().id)
        assertEquals("hi", message)
        assertEquals(emptyList<Item>(), h.items(before))
    }

    @Test fun aMessageSentMidAnswerStopsItAndIsAnswered() = runBlocking {
        val endless = object : PhoneProvider {
            val asked = CopyOnWriteArrayList<PhoneAsk>()
            override fun answer(ask: PhoneAsk): Flow<PhoneEvent> = flow {
                asked += ask
                if (asked.size > 1) { emit(PhoneEvent.Text("Done")); emit(PhoneEvent.Done(null)) } else { emit(PhoneEvent.Text("Partial")); awaitCancellation() }
            }
        }
        val h = Harness(endless)
        val tid = h.begin("first")
        h.writing(tid)
        h.send(tid, "second", "steer")
        h.until("answered") { endless.asked.size == 2 && h.row(tid)?.run_state == "idle" }
        assertEquals(listOf("first", "Partial", "second", "Done"), h.said(tid))
    }

    @Test fun queuedMessagesWaitForTheAnswerAndNeverRunTwoTurnsAtOnce() = runBlocking {
        val gate = Gate()
        val h = Harness(gate)
        val tid = h.begin("one")
        h.writing(tid)
        h.send(tid, "two", "queue")
        h.send(tid, "three", "queue")
        delay(100)
        assertEquals("nothing starts while the first answer runs", 1, gate.asked.size)
        gate.release()
        h.until("second") { gate.asked.size == 2 }
        delay(100)
        assertEquals("one turn at a time", 2, gate.asked.size)
        gate.release()
        h.until("third") { gate.asked.size == 3 }
        gate.release()
        h.idle(tid)
        assertEquals("the first answer wasn't cut off", listOf("one", "Answer 1", "two", "Answer 2", "three", "Answer 3"), h.said(tid))
    }

    @Test fun onlyTheAgentAskedForGetsTheWords() = runBlocking {
        val h = Harness()
        assertEquals("bad_request", refused { h.host.request(ClientMessage.NewThread("", "direct:gone", null, "hi", false)) }.code)
        assertEquals("another agent didn't get the words in its place", 0, h.scripted.asked.size)
    }

    @Test fun aStoppedHostWritesNothingMore() = runBlocking {
        val h = Harness()
        val tid = h.start("hi")
        h.host.stop()
        h.act(tid, ThreadAction.Rename("Changed"))
        assertEquals("another host may own the store now", "Hi", Harness(root = h.root).snapshot().first().title)
    }

    @Test fun whatThePhoneCantDoIsntOffered() = assertEquals(listOf("delete"), PhoneHost.FEATURES)

    // Tools

    @Test fun aToolCallRunsAndTheModelAnswersWithWhatItSaid() = runBlocking {
        val call = PhoneToolCall("toolu_1", "web_fetch", """{"url":"https://swift.org"}""")
        val raw = """[{"type":"text","text":"Let me read it."},{"type":"tool_use","id":"toolu_1","name":"web_fetch","input":{"url":"https://swift.org"}}]"""
        val h = Harness(Scripted(listOf(
            listOf(PhoneEvent.Text("Let me read it."), PhoneEvent.Call(call), PhoneEvent.Done(raw)),
            listOf(PhoneEvent.Text("Swift is a language."), PhoneEvent.Done("""[{"type":"text","text":"Swift is a language."}]""")),
        )))
        val ran = CopyOnWriteArrayList<Pair<String, Int>>()
        h.runner = { c, limit -> ran += c.id to limit; ToolAnswer("Swift: a general-purpose language.", false) }
        val tid = h.start("what is swift.org about")
        assertEquals(listOf("toolu_1" to 40_000), ran.toList())
        assertEquals("the model was told of its tools", listOf("web_fetch"), h.scripted.asked.first().tools.map { it.name })
        val items = h.items(tid)
        val tool = items.first { it.kind == "tool" }
        assertEquals(listOf("done", "web", "Read swift.org", "Swift: a general-purpose language."), listOf(tool.status, tool.tool, tool.title, tool.output))
        assertEquals(listOf("Let me read it.", "Swift is a language."), items.filter { it.kind == "assistant" }.map { it.text })
        // The second round was asked with the call and its result.
        val second = h.scripted.asked[1].messages
        assertEquals(listOf(PhoneMessage.Role.USER, PhoneMessage.Role.ASSISTANT, PhoneMessage.Role.TOOL), second.map { it.role })
        assertEquals(listOf("toolu_1"), second[1].calls.map { it.id })
        assertEquals("toolu_1" to "Swift: a general-purpose language.", second[2].call?.id to second[2].text)

        // The next turn sends it all back from the saved thread, each round's blocks whole.
        h.scripted.rounds = listOf(listOf(PhoneEvent.Text("ok"), PhoneEvent.Done(null)))
        h.send(tid, "thanks")
        h.until("second turn") { h.scripted.asked.size == 3 && h.row(tid)?.run_state == "idle" }
        val third = h.scripted.asked.last().messages
        assertEquals(
            listOf(PhoneMessage.Role.USER, PhoneMessage.Role.ASSISTANT, PhoneMessage.Role.TOOL, PhoneMessage.Role.ASSISTANT, PhoneMessage.Role.USER),
            third.map { it.role },
        )
        assertEquals(raw, third[1].raw)
        assertEquals("toolu_1", third[1].calls.first().id)
        assertEquals("Swift is a language.", third[3].text)
    }

    private fun asksForAPage() = listOf(PhoneEvent.Call(PhoneToolCall(PhoneToolCall.newId(), "web_fetch", "{}")), PhoneEvent.Done(null))

    @Test fun aTurnThatKeepsCallingToolsStopsAfterItsRounds() = runBlocking {
        val h = Harness(Scripted(listOf(asksForAPage())))
        val ran = CopyOnWriteArrayList<String>()
        h.runner = { c, _ -> ran += c.id; ToolAnswer("again", false) }
        val tid = h.start("loop")
        // Its rounds of tools, then one answer without any, which still called one: not run.
        assertEquals(PhoneHost.MAX_ROUNDS + 1, h.scripted.asked.size)
        assertEquals(PhoneHost.MAX_ROUNDS, ran.size)
        assertTrue("the last answer may call no tool", h.scripted.asked.last().final)
        val items = h.items(tid)
        assertTrue(items.any { it.kind == "notice" && "Stopped after ${PhoneHost.MAX_ROUNDS} rounds" in it.text.orEmpty() })
        assertTrue(items.any { it.kind == "tool" && it.status == "failed" && "used up" in it.output.orEmpty() })
        assertTrue(items.any { it.kind == "turn_end" })
    }

    @Test fun theLastRoundsResultsAreReadInOneMoreAnswer() = runBlocking {
        val h = Harness(Scripted(List(PhoneHost.MAX_ROUNDS) { asksForAPage() } + listOf(listOf(PhoneEvent.Text("From what I read: done."), PhoneEvent.Done(null)))))
        val tid = h.start("read a lot")
        val last = h.scripted.asked.last().messages.last()
        assertEquals("the twelfth round's result was read", PhoneMessage.Role.TOOL to "page", last.role to last.text)
        val items = h.items(tid)
        assertTrue(items.any { it.kind == "assistant" && it.text == "From what I read: done." })
        assertFalse("nothing was cut short", items.any { it.kind == "notice" })
    }

    @Test fun aTurnWithoutToolsIsToldItCantOpenLinksAndTheNextOneHasThem() = runBlocking {
        val h = Harness()
        h.given = emptyList()
        val tid = h.start("what does https://swift.org say")
        val first = h.scripted.asked.first()
        assertEquals(emptyList<PhoneToolSpec>(), first.tools)
        assertTrue("You can't open links" in first.system && "never describe or guess" in first.system)
        assertFalse("web_fetch" in first.system)
        assertEquals("the message goes as it was written", "what does https://swift.org say", first.messages.last().text)

        h.given = PhoneTools.ALL
        h.send(tid, "and now")
        h.until("second turn") { h.scripted.asked.size == 2 && h.row(tid)?.run_state == "idle" }
        val second = h.scripted.asked.last()
        assertEquals(listOf("web_fetch"), second.tools.map { it.name })
        assertTrue("use it to read links" in second.system && "can't open links" !in second.system)
    }

    /** A conversation that read a page before can have the model ask for one again. */
    @Test fun aToolTheTurnWasntGivenIsntRun() = runBlocking {
        val h = Harness(Scripted(listOf(asksForAPage(), listOf(PhoneEvent.Text("I can't open that here."), PhoneEvent.Done(null)))))
        h.given = emptyList()
        val ran = CopyOnWriteArrayList<String>()
        h.runner = { c, _ -> ran += c.id; ToolAnswer("", false) }
        val tid = h.start("read it")
        assertEquals(0, ran.size)
        val items = h.items(tid)
        assertTrue(items.any { it.kind == "tool" && it.status == "failed" && "no tool called web_fetch" in it.output.orEmpty() })
        assertTrue(items.any { it.kind == "assistant" && it.text == "I can't open that here." })
    }

    // Who gets it

    @Test fun aQueuedMessageGoesOnlyToTheAgentItWasSentFor() = runBlocking {
        val gate = Gate()
        val h = Harness(gate)
        val other = AgentOption("direct:openrouter", "OpenRouter", "x/chat", listOf(ModelOption("x/chat", "Chat")))
        h.agents = listOf(agent, other)
        h.mayShare = { false }
        val tid = h.begin("one")
        h.writing(tid)
        h.send(tid, "two", "queue")
        // The thread moves to OpenRouter before "two" goes; the user agreed only to Anthropic.
        h.host.request(ClientMessage.SetPrefs(tid, agent = other.key))
        assertEquals(other.key, h.row(tid)?.agent?.key)
        gate.release()
        h.idle(tid)
        delay(50)
        assertEquals("two wasn't sent to OpenRouter", 1, gate.asked.size)
        assertTrue(h.items(tid).any { it.kind == "error" && "Not sent" in it.text.orEmpty() && "two" in it.text.orEmpty() })

        // Once it's agreed to, a message queued for another agent goes.
        h.mayShare = { true }
        h.send(tid, "three")
        h.until("three") { gate.asked.size == 2 }
        h.send(tid, "four", "queue")
        h.host.request(ClientMessage.SetPrefs(tid, agent = agent.key))
        gate.release()
        h.until("four") { gate.asked.size == 3 }
        gate.release()
        h.idle(tid)
    }

    /** A server of the user's own keeps its agent when its address is changed: the yes was for the old address. */
    @Test fun aQueuedMessageDoesntFollowAServerToANewAddress() = runBlocking {
        val gate = Gate()
        val h = Harness(gate)
        val address = java.util.concurrent.atomic.AtomicReference("a.local")
        h.recipient = { address.get() }
        h.mayShare = { address.get() == "a.local" }
        val tid = h.begin("one")
        h.writing(tid)
        h.send(tid, "two", "queue")
        address.set("b.local")
        gate.release()
        h.idle(tid)
        delay(50)
        assertEquals(1, gate.asked.size)
    }

    /** An effort the next model doesn't take would be refused on every turn, with no way to see why. */
    @Test fun anotherModelGetsAnEffortItTakes() = runBlocking {
        val h = Harness()
        val few = AgentOption("direct:few", "Few", "few", listOf(ModelOption("few", "Few", listOf("low", "high")), ModelOption("none", "None")))
        h.agents = listOf(agent, few)
        val tid = h.start("hi")
        h.host.request(ClientMessage.SetPrefs(tid, effort = "max"))
        assertEquals("max", h.row(tid)?.effort)
        h.host.request(ClientMessage.SetPrefs(tid, agent = few.key, model = "few"))
        assertEquals("high", h.row(tid)?.effort)
        h.host.request(ClientMessage.SetPrefs(tid, model = "none"))
        assertEquals("none" to null, h.row(tid)?.model to h.row(tid)?.effort)
    }

    @Test fun aLinkIsSomethingWebFetchCouldRead() {
        for (yes in listOf(
            "what does https://swift.org/about say?", "see (http://example.com).", "[docs](https://developer.apple.com/swift)",
            "look at www.example.co.uk please", "read trekdesktop.com/privacy", "is example.com up?",
        )) assertTrue(yes, PhoneTools.hasLink(yes))
        for (no in listOf(
            "hello", "fix README.md and main.rs", "mail me@example.com", "http://localhost:3000 is broken", "https://192.168.1.4/admin",
            "http://nas.local", "version 1.2.3", "the end.Then more", "ftp://example.com/x", "e.g. this",
        )) assertFalse(no, PhoneTools.hasLink(no))
    }

    @Test fun aThreadSavedBeforeToolsStillReads() = runBlocking {
        val h = Harness()
        val tid = h.start("hi")
        // As an older build wrote it: no `calls`, no `rounds`.
        val old = JsonObject(wireJson.parseToJsonElement(h.saved(tid)).jsonObject - "calls" - "rounds")
        val t = wireJson.decodeFromString<PhoneThread>(old.toString())
        assertEquals(tid, t.summary.id)
        assertTrue(t.calls.isEmpty() && t.rounds.isEmpty() && t.items.isNotEmpty())
    }

    private companion object { const val HELLO = """[{"type":"text","text":"Hello there."}]""" }
}
