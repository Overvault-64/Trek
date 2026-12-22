package dev.trek.mobile

import dev.trek.mobile.model.HostThread
import dev.trek.mobile.model.ThreadSections
import dev.trek.mobile.proto.AgentRef
import dev.trek.mobile.proto.BasecampReply
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.Needs
import dev.trek.mobile.proto.NoteReply
import dev.trek.mobile.proto.SearchHit
import dev.trek.mobile.proto.SearchReply
import dev.trek.mobile.proto.ServerMessage
import dev.trek.mobile.proto.ThreadSummary
import dev.trek.mobile.proto.UsageReply
import dev.trek.mobile.proto.wireJson
import dev.trek.mobile.ui.SearchMerge
import dev.trek.mobile.ui.peakUsed
import androidx.compose.ui.text.SpanStyle
import kotlinx.serialization.json.jsonObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ListExtrasTest {
    private fun row(id: String, title: String, at: Long = 0, section: String = "inbox", pinned: Boolean = false, needs: Needs? = null) =
        HostThread("h", ThreadSummary(id, title, agent = AgentRef("codex", "Codex"), updated_at = at, section = section, pinned = pinned, needs = needs))

    @Test fun aPinnedThreadThatAsksStaysUnderPinnedOnly() {
        val asks = row("a", "Fix it", section = "pinned", pinned = true, needs = Needs("approval", "Run tests"))
        val s = ThreadSections.of(listOf(asks, row("b", "Other")))
        assertEquals(listOf("a"), s.pinned.map { it.thread.id })
        assertTrue(s.needsYou.isEmpty())
    }

    @Test fun localSearchMatchesTitleProjectAgentAndBranchNewestFirst() {
        val rows = listOf(row("a", "Fix the parser", at = 1), row("b", "Parser docs", at = 2), row("c", "Other", at = 3))
        assertEquals(listOf("b", "a"), SearchMerge.local(rows, "parser").map { it.thread.id })
        assertEquals(listOf("c", "b", "a"), SearchMerge.local(rows, "codex").map { it.thread.id })
    }

    @Test fun theComputersFindsComeFirstWhileTheyFitWhatsTyped() {
        val local = listOf(row("a", "Fix the parser"), row("b", "Parser docs"))
        val found = SearchReply("pars", listOf(SearchHit(ThreadSummary("z", "Old parser thread"), "…the parser…", listOf(listOf(4, 10))), SearchHit(local[0].thread)))
        assertEquals(listOf("z", "a", "b"), SearchMerge.merge("h", found, "parser", local).map { it.first.thread.id })
        // Typed on past what was found: the old finds go.
        assertEquals(listOf("a", "b"), SearchMerge.merge("h", found, "docs", local).map { it.first.thread.id })
    }

    @Test fun aSnippetsRangesCountCharactersNotUnits() {
        val s = SearchMerge.snippet("😀 race on token", listOf(listOf(2, 6)), SpanStyle())
        assertEquals("😀 race on token", s.text)
        val bold = s.spanStyles.single()
        assertEquals("race", s.text.substring(bold.start, bold.end))
    }

    @Test fun repliesAreReadByTheirScreens() {
        val usage = ServerMessage.decode("""{"type":"usage","re":"1","providers":[{"agent":{"key":"codex","name":"Codex"},"plan":"Pro","limits":[{"label":"Weekly","percent":64.0}]}],"picked":true}""") as ServerMessage.Reply
        val u = usage.read<UsageReply>()
        assertEquals("1", usage.re)
        assertEquals(64.0, peakUsed(u)!!, 0.0)
        val bc = (ServerMessage.decode("""{"type":"basecamp","re":"2","range":"week","review":[{"thread_id":"t","title":"x","status":"needs_you","needs_you":true}],"totals":{"threads":4,"turns":20,"tokens_label":"182K","cost":"$1.28","failed":1,"agent_time":"1h 2m"}}""") as ServerMessage.Reply).read<BasecampReply>()
        assertEquals("week", bc.range)
        assertTrue(bc.review.single().needs_you)
        val note = (ServerMessage.decode("""{"type":"note","re":"3","note":{"id":"n","title":"T","body":"T\nx","modified":5}}""") as ServerMessage.Reply).read<NoteReply>()
        assertEquals(5L, note.note.modified)
    }

    @Test fun aSaveWithoutWhenItWasReadWritesRegardless() {
        val forced = wireJson.parseToJsonElement(ClientMessage.SaveNote("n", "x", null).encode("1")).jsonObject
        assertFalse("modified" in forced)
        val checked = wireJson.parseToJsonElement(ClientMessage.SaveNote("n", "x", 7).encode("1")).jsonObject
        assertEquals("7", checked["modified"].toString())
    }

    @Test fun aWaitingSubAgentRaisesItsParentNotItself() {
        val demo = dev.trek.mobile.demo.DemoData(1_800_000_000_000)
        val rows = demo.threads.map { HostThread("demo", it) }
        val needs = ThreadSections.of(rows).needsYou.map { it.thread.id }
        assertTrue("t-profile" in needs)
        assertFalse("t-profile-bench" in needs)
        val parent = demo.threads.first { it.id == "t-profile" }
        assertEquals("t-profile-bench", parent.needs_thread)
        // The parent's screen answers the sub-agent's request, read from the sub-agent's own transcript.
        assertTrue(demo.items["t-profile-bench"].orEmpty().any { it.isPendingRequest && it.kind == "approval" })
    }
}
