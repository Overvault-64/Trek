package dev.trek.mobile

import dev.trek.mobile.demo.DemoSubAgents
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.ServerMessage
import dev.trek.mobile.proto.SubAgentView
import dev.trek.mobile.proto.wireJson
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test

/** Opening one of the agent's own sub-agents: the messages, the reply, and the demo's answers. */
class SubAgentViewTest {
    @Test fun asksAndSteersAsTheComputerReads() {
        val ask = wireJson.parseToJsonElement(ClientMessage.SubAgent("t-1", "toolu-1").encode("7")).jsonObject
        assertEquals("sub_agent", ask["type"]!!.jsonPrimitive.content)
        assertEquals("t-1", ask["thread_id"]!!.jsonPrimitive.content)
        assertEquals("toolu-1", ask["call_id"]!!.jsonPrimitive.content)
        val stop = wireJson.parseToJsonElement(ClientMessage.SubAgentAction("t-1", "toolu-1", "stop").encode("8")).jsonObject
        assertEquals("sub_agent_action", stop["type"]!!.jsonPrimitive.content)
        assertEquals("stop", stop["action"]!!.jsonPrimitive.content)
        assertNull(stop["text"])
        val say = wireJson.parseToJsonElement(ClientMessage.SubAgentAction("t-1", "toolu-1", "message", "Skip the tests").encode("9")).jsonObject
        assertEquals("Skip the tests", say["text"]!!.jsonPrimitive.content)
    }

    @Test fun readsTheReplyAndKeepsWhatItCantRead() {
        val text = """{"type":"sub_agent","re":"7","thread_id":"t-1","call_id":"toolu-1",
            "link":{"agent":{"key":"codex","name":"Codex"},"label":"layout timer","state":"running","since":1000},
            "prompt":"Time it","earlier":2,"can_stop":true,"can_message":true,
            "items":[{"id":"s0","seq":0,"kind":"assistant","text":"On it"},{"id":"s1","kind":"from_the_future","x":1},
                     {"id":"s2","seq":2,"kind":"tool","tool":"command","title":"Run command","detail":"cargo bench","status":"running"}]}"""
        val reply = ServerMessage.decode(text) as ServerMessage.Reply
        assertEquals("sub_agent", reply.type)
        val log = reply.read<SubAgentView>()
        assertEquals("layout timer", log.link.label)
        assertEquals(2, log.earlier)
        assertTrue(log.can_stop && log.can_message && log.keepsChanging)
        assertEquals(listOf("assistant", "from_the_future", "tool"), log.steps.map { it.kind })
        assertFalse(log.copy(gone = true).keepsChanging)
    }

    @Test fun theDemosShowMoreStepsAsTheyWork() {
        val now = 1_000_000L
        val demo = DemoSubAgents(now)
        val first = demo.log("t-inbox", "toolu-scout", now)!!
        assertEquals(3, first.steps.size)
        assertTrue(first.can_stop)
        assertFalse(first.can_message)
        assertTrue(first.no_message!!.startsWith("Claude Code doesn't take messages"))
        val later = demo.log("t-inbox", "toolu-scout", now + 14_000)!!
        assertEquals(7, later.steps.size)
        assertEquals("Read basecamp.rs · 5 steps", later.link.detail)
        val done = demo.log("t-inbox", "toolu-copy", now)!!
        assertFalse(done.can_stop)
        assertTrue(done.answer!!.startsWith("Two of the three"))
        assertNull(demo.log("t-inbox", "no-such", now))
    }

    @Test fun aStopEndsWhatRanAndAMessageGetsAReply() {
        val now = 1_000_000L
        val demo = DemoSubAgents(now)
        demo.log("t-profile", "agent-layout", now)
        val said = demo.act("t-profile", "agent-layout", "message", "  Only the row kinds  ", now + 5_000)
        assertEquals("user", said.steps.last().kind)
        assertEquals("Only the row kinds", said.steps.last().text)
        val replied = demo.log("t-profile", "agent-layout", now + 7_000)!!
        assertEquals("assistant", replied.steps.last().kind)
        val stopped = demo.act("t-profile", "agent-layout", "stop", null, now + 8_000)
        assertEquals("stopped", stopped.link.state)
        assertFalse(stopped.keepsChanging || stopped.can_stop || stopped.can_message)
        assertEquals("Stopped by the user.", stopped.answer)
        assertTrue(stopped.steps.none { it.status == "running" })
        try {
            demo.act("t-inbox", "toolu-scout", "message", "hi", now)
            fail("Claude Code's take no message")
        } catch (e: RequestFailed) {
            assertTrue(e.message!!.contains("doesn't take messages"))
        }
        try {
            demo.act("t-inbox", "toolu-copy", "stop", null, now)
            fail("a finished one can't be stopped")
        } catch (e: RequestFailed) {
            assertEquals("It has already finished.", e.message)
        }
    }
}
