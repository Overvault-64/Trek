package dev.trek.mobile

import dev.trek.mobile.proto.BasecampReply
import dev.trek.mobile.proto.HomeMessage
import dev.trek.mobile.proto.MachineInfoReply
import dev.trek.mobile.proto.NoteReply
import dev.trek.mobile.proto.NotesReply
import dev.trek.mobile.proto.SearchReply
import dev.trek.mobile.proto.ServerMessage
import dev.trek.mobile.proto.SnoozePreset
import dev.trek.mobile.proto.ThreadAction
import dev.trek.mobile.proto.UsageReply
import dev.trek.mobile.ui.peakUsed
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** The list's, Search's, Usage's, Basecamp's and Notes' messages, as docs/MOBILE.md writes them. */
class HomeMessagesTest {
    private inline fun <reified T> read(text: String): T = (ServerMessage.decode(text) as ServerMessage.Reply).read()
    private fun action(a: ThreadAction) = a.json().toString()

    @Test fun threadActions() {
        assertEquals("""{"kind":"pin"}""", action(ThreadAction.Pin))
        assertEquals("""{"kind":"rename","title":"Fix the parser"}""", action(ThreadAction.Rename("Fix the parser")))
        assertEquals("""{"kind":"snooze","preset":"tomorrow"}""", action(ThreadAction.Snooze(preset = SnoozePreset.TOMORROW)))
        assertEquals("""{"kind":"snooze","until":1791100800000}""", action(ThreadAction.Snooze(until = 1791100800000)))
        assertEquals("""{"kind":"delete"}""", action(ThreadAction.Delete(false)))
        assertEquals("""{"kind":"delete","confirmed":true}""", action(ThreadAction.Delete(true)))
        assertEquals("""{"type":"thread_action","id":"20","thread_id":"01J","action":{"kind":"settle"}}""",
            HomeMessage.Act("01J", ThreadAction.Settle).encode("20"))
    }

    @Test fun usageReads() {
        val m = read<UsageReply>("""{"type":"usage","re":"1","providers":[
            {"agent":{"key":"claude-code","name":"Claude Code","logo":"claude-code"},"plan":"Claude Max",
             "limits":[{"label":"5-hour limit","percent":21.4,"resets_at":1791030000000,"window":"5h"},{"label":"Weekly limit","percent":63}]},
            {"agent":7},
            {"agent":{"key":"goose","name":"Goose"},"no_limits":true}],"loading":true,"picked":false}""")
        assertEquals(listOf("claude-code", "goose"), m.providers.map { it.agent.key })
        assertEquals("37% left · Weekly limit", m.providers[0].summary)
        assertEquals(63.0, peakUsed(m)!!, 0.0)
        assertTrue(m.loading && m.providers[1].saysNoLimits)
    }

    @Test fun basecampReads() {
        val m = read<BasecampReply>("""{"type":"basecamp","re":"2","range":"today","greeting":"Good evening","title":"Today's trek","updated_at":1,
            "review":[{"thread_id":"01J","title":"Fix","status":"needs_you","label":"Approval","agent":{"key":"codex","name":"Codex"},"updated_at":3,"needs_you":true},{"title":"no id"}],
            "totals":{"threads":5,"turns":18,"tokens":182000,"tokens_label":"182K","cost":"—","agent_secs":2520,"agent_time":"42m"},
            "chart":{"step":"hour","bars":[{"label":"2 PM–3 PM","turns":4,"line":"2 PM–3 PM · 4 turns"}],"ticks":[{"bar":0,"label":"2 PM"}],"turns":4,"total":"4 turns"},
            "projects":[{"label":"trek","threads":2,"turns":9,"tokens":1,"tokens_label":"1","cost":"—"}],
            "a_new_field":[1]}""")
        assertEquals(listOf("01J"), m.review.map { it.thread_id })
        assertEquals("42m", m.totals?.agent_time)
        assertEquals(4, m.chart?.bars?.single()?.turns)
    }

    @Test fun notesAndSearchRead() {
        val notes = read<NotesReply>("""{"type":"notes","re":"3","notes":[{"id":"1","title":"Groceries","preview":"milk bread","modified":5},{"title":"lost"}]}""")
        assertEquals("Groceries", notes.notes.single().title)
        assertEquals("# Groceries", read<NoteReply>("""{"type":"note","re":"4","note":{"id":"1","title":"Groceries","body":"# Groceries","modified":5}}""").note.body)
        val found = read<SearchReply>("""{"type":"search_results","re":"5","query":"auth","results":[
            {"thread":{"id":"01J","title":"Fix auth"}},{"thread":{"id":"02J","title":"Other"},"snippet":"the auth test","ranges":[[4,8]]},{"snippet":"no thread"}]}""")
        assertEquals(listOf(emptyList(), listOf(listOf(4, 8))), found.results.map { it.ranges })
        assertEquals("macos", read<MachineInfoReply>("""{"type":"machine_info","re":"6","name":"Studio","platform":"macos"}""").platform)
    }
}
