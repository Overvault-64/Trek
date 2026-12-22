package dev.trek.mobile

import dev.trek.mobile.demo.DemoHost
import dev.trek.mobile.model.HostUi
import dev.trek.mobile.model.ThreadActions
import dev.trek.mobile.net.ConnectionState
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.net.Transport
import dev.trek.mobile.net.TrekConnection
import dev.trek.mobile.proto.HomeMessage
import dev.trek.mobile.proto.HostInfo
import dev.trek.mobile.proto.OpenSideChat
import dev.trek.mobile.proto.Section
import dev.trek.mobile.proto.ServerMessage
import dev.trek.mobile.proto.SideChatReply
import dev.trek.mobile.proto.SnoozePreset
import dev.trek.mobile.proto.ThreadAction
import dev.trek.mobile.proto.ThreadSummary
import dev.trek.mobile.ui.awayWords
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test

/** What a row can do, as the demo's computer answers it, and what the list says about it. */
@OptIn(ExperimentalCoroutinesApi::class)
class ThreadActionsTest {
    private class Heard : TrekConnection.Listener {
        val rows = linkedMapOf<String, ThreadSummary>()
        override fun onState(state: ConnectionState) = Unit
        override fun onWelcome(host: HostInfo, address: String, routes: List<String>, features: List<String>) = Unit
        override fun onMessage(message: ServerMessage) {
            when (message) {
                is ServerMessage.Snapshot -> message.threads.forEach { rows[it.id] = it }
                is ServerMessage.Thread -> rows[message.thread.id] = message.thread
                is ServerMessage.ThreadRemoved -> rows.remove(message.threadId)
                else -> Unit
            }
        }
    }

    private fun TestScope.demo(heard: Heard) = DemoHost(backgroundScope, heard).also { it.start(); advanceTimeBy(1_000); runCurrent() }

    @Test fun snoozingMovesTheRowAndWakingBringsItBack() = runTest {
        val heard = Heard()
        val host = demo(heard)
        host.request(HomeMessage.Act("t-worktree", ThreadAction.Snooze(preset = SnoozePreset.HOUR)), 1_000)
        assertEquals(Section.SNOOZED, heard.rows.getValue("t-worktree").sectionKind)
        assertTrue(heard.rows.getValue("t-worktree").snoozed_until!! > System.currentTimeMillis())
        host.request(HomeMessage.Act("t-worktree", ThreadAction.Wake), 1_000)
        assertEquals(Section.INBOX, heard.rows.getValue("t-worktree").sectionKind)
        assertNull(heard.rows.getValue("t-worktree").snoozed_until)
    }

    @Test fun deletingAsksFirstAndTakesTheSubAgentsToo() = runTest {
        val heard = Heard()
        val host = demo(heard)
        try {
            host.request(HomeMessage.Act("t-profile", ThreadAction.Delete(confirmed = false)), 1_000)
            fail("it must ask first")
        } catch (e: RequestFailed) {
            assertEquals("conflict", e.code)
            assertTrue(e.message!!.contains("Its sub-agent is deleted with it."))
        }
        assertTrue("t-profile" in heard.rows)
        host.request(HomeMessage.Act("t-profile", ThreadAction.Delete(confirmed = true)), 1_000)
        assertTrue("t-profile" !in heard.rows && "t-profile-bench" !in heard.rows)
    }

    @Test fun theToastSaysHowLong() {
        assertEquals(
            listOf("Snoozed for 1 hour", "Snoozed for 3 hours", "Snoozed until tomorrow morning", "Snoozed until next week"),
            SnoozePreset.entries.map(ThreadActions::snoozed),
        )
    }

    @Test fun thePillSaysWhichComputerIsAway() {
        fun host(name: String, state: ConnectionState) = HostUi(name, name, state, Transport.Plain, "a:1")
        val here = host("PC", ConnectionState.Connected("a:1"))
        val away = host("Sam’s MacBook Pro", ConnectionState.Searching("Looking"))
        assertNull(awayWords(listOf(here)))
        assertNull("not started yet isn't out of reach", awayWords(listOf(host("Mini", ConnectionState.Stopped))))
        assertEquals("Can't reach MacBook Pro", awayWords(listOf(here, away))?.words)
        assertEquals("2 machines offline", awayWords(listOf(away, host("Mini", ConnectionState.Unauthorized("No"))))?.words)
        assertEquals("Not let in yet", awayWords(listOf(host("Mini", ConnectionState.Refused("Wait"))))?.words)
    }

    /** A side chat beside a sub-agent is nobody's sub-agent: the thread above lists it with none of its own. */
    @Test fun aSideChatBesideASubAgentHasNoParent() = runTest {
        val demo = demo(Heard())
        val reply = demo.request(OpenSideChat("t-profile-bench", "Which run is the baseline?"), 5_000) as ServerMessage.Reply
        val side = reply.read<SideChatReply>().side!!
        assertNull(side.parent_id)
        assertEquals("Which run is the baseline?", side.title)
    }
}
