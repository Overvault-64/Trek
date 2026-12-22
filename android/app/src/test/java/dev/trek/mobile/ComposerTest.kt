package dev.trek.mobile

import dev.trek.mobile.model.ComposerRules
import dev.trek.mobile.model.NewThreadDefaults
import dev.trek.mobile.model.ThreadStore
import dev.trek.mobile.proto.AgentOption
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.Item
import dev.trek.mobile.proto.ModelOption
import dev.trek.mobile.proto.ServerMessage
import dev.trek.mobile.proto.wireJson
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ComposerTest {
    private fun obj(s: String): JsonObject = wireJson.parseToJsonElement(s).jsonObject
    private fun item(id: String, seq: Long = 0, kind: String = "assistant", text: String = id) = Item(id = id, seq = seq, kind = kind, text = text)

    @Test fun theButtonIsSendWithWordsStopWhileWorkingAndOffOtherwise() {
        assertEquals(ComposerRules.Button.SEND, ComposerRules.button(working = false, text = "hi"))
        assertEquals(ComposerRules.Button.SEND, ComposerRules.button(working = true, text = "hi"))
        assertEquals(ComposerRules.Button.STOP, ComposerRules.button(working = true, text = "  "))
        assertEquals(ComposerRules.Button.OFF, ComposerRules.button(working = false, text = ""))
    }

    @Test fun aModeGoesOnlyWhileATurnRunsAndFollowsTheComputerUntilPicked() {
        assertNull(ComposerRules.mode(working = false, picked = "queue", computer = "queue"))
        assertEquals("steer", ComposerRules.mode(working = true, picked = null, computer = null))
        assertEquals("steer", ComposerRules.mode(working = true, picked = null, computer = "steer"))
        assertEquals("queue", ComposerRules.mode(working = true, picked = null, computer = "queue"))
        assertEquals("steer", ComposerRules.mode(working = true, picked = "steer", computer = "queue"))
    }

    @Test fun newThreadsStartFromTheComputersDefaultsWhileTheyHold() {
        val agents = listOf(
            AgentOption("codex", "Codex", models = listOf(ModelOption("gpt-6", "GPT-6"))),
            AgentOption("claude-code", "Claude Code", models = listOf(ModelOption("opus", "Opus"), ModelOption("sonnet", "Sonnet"))),
        )
        val agent = NewThreadDefaults.agent(agents, "claude-code")
        assertEquals("claude-code", agent?.key)
        assertEquals("sonnet", NewThreadDefaults.model(agent, "claude-code", "sonnet"))
        // A model the agent no longer offers falls back to the agent's own default.
        assertNull(NewThreadDefaults.model(agent, "claude-code", "retired"))
        // Another agent than the default: its own default model.
        assertNull(NewThreadDefaults.model(agents[0], "claude-code", "sonnet"))
        // A default agent the computer no longer has: its first.
        assertEquals("codex", NewThreadDefaults.agent(agents, "gone")?.key)
        assertNull(NewThreadDefaults.agent(emptyList(), "codex"))
    }

    @Test fun earlierPagesGoBeforeAndAreAskedFromTheFirstItemInOrder() {
        val s = ThreadStore().transcript(reset = true, items = listOf(item("r9", 9, "approval"), item("i10", 10), item("i11", 11)), seq = 11, more = true)
        assertEquals("i10", s.pageBefore)
        val paged = s.page(listOf(item("i8", 8), item("i9", 9), item("i10", 10)), more = false)
        assertEquals(listOf("i8", "i9", "r9", "i10", "i11"), paged.items.map { it.id })
        assertFalse(paged.more)
        assertEquals(s.generation, paged.generation)
    }

    @Test fun aPageThatRepeatsAnIdKeepsItOnce() {
        val s = ThreadStore().transcript(reset = true, items = listOf(item("i10", 10)), seq = 10, more = true)
        val paged = s.page(listOf(item("i8", 8), item("i8", 8), item("i9", 9)), more = false)
        assertEquals(listOf("i8", "i9", "i10"), paged.items.map { it.id })
    }

    @Test fun aRewriteStartsANewGeneration() {
        val s = ThreadStore().transcript(reset = true, items = listOf(item("i1", 1)), seq = 1, more = true)
        val more = s.transcript(reset = false, items = listOf(item("i2", 2)), seq = 2, more = false)
        assertEquals(s.generation, more.generation)
        assertTrue("a continuation keeps `more`", more.more)
        val rewound = more.transcript(reset = true, items = listOf(item("i1", 3)), seq = 3, more = false)
        assertEquals(s.generation + 1, rewound.generation)
    }

    @Test fun sendNewThreadAndPagesAreShapedAsTheMacReadsThem() {
        val steer = obj(ClientMessage.Send("t", "also the docs", "steer").encode("1"))
        assertEquals("send", steer["type"]!!.jsonPrimitive.content)
        assertEquals("steer", steer["mode"]!!.jsonPrimitive.content)
        assertNull("idle: no mode", obj(ClientMessage.Send("t", "go", null).encode("2"))["mode"])

        val start = obj(ClientMessage.NewThread("", "codex", null, "Add rate limiting", worktree = false).encode("3"))
        assertEquals("new_thread", start["type"]!!.jsonPrimitive.content)
        assertEquals("", start["project_id"]!!.jsonPrimitive.content)
        assertNull("default model: left out", start["model"])
        assertEquals("false", start["worktree"]!!.jsonPrimitive.content)

        val page = obj(ClientMessage.TranscriptBefore("t", "i340", 200).encode("4"))
        assertEquals("transcript_before", page["type"]!!.jsonPrimitive.content)
        assertEquals("i340", page["before"]!!.jsonPrimitive.content)
        assertEquals(200, page["limit"]!!.jsonPrimitive.content.toInt())
        assertEquals("interrupt", obj(ClientMessage.Interrupt("t").encode("5"))["type"]!!.jsonPrimitive.content)
    }

    @Test fun settingsAndQueuedFollowUpsDecode() {
        val s = ServerMessage.decode(
            """{"type":"settings","re":"17","default_agent":"claude-code","default_model":"opus","default_effort":"high","follow_up":"queue","session_approvals":true}""",
        ) as ServerMessage.Settings
        assertEquals("claude-code", s.defaultAgent)
        assertEquals("opus", s.defaultModel)
        assertEquals("queue", s.followUp)
        assertEquals(true, s.sessionApprovals)

        val t = ServerMessage.decode(
            """{"type":"thread","thread":{"id":"t1","title":"x","run_state":"working","queued":[{"text":"then the tests","images":0,"from":"phone"},{"images":2}]}}""",
        ) as ServerMessage.Thread
        assertEquals(listOf("then the tests", ""), t.thread.queued.map { it.text })
        assertEquals(2, t.thread.queued[1].images)

        val page = ServerMessage.decode("""{"type":"transcript_page","re":"8","thread_id":"t1","items":[{"id":"i1","seq":1,"kind":"user","text":"hi"}],"more":true}""") as ServerMessage.TranscriptPage
        assertEquals("i1", page.items.single().id)
        assertTrue(page.more)
    }
}
