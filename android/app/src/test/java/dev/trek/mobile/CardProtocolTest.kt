package dev.trek.mobile

import dev.trek.mobile.demo.DemoCards
import dev.trek.mobile.proto.CardAction
import dev.trek.mobile.proto.CardKind
import dev.trek.mobile.proto.CardPhase
import dev.trek.mobile.proto.CheckState
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.RemoteCard
import dev.trek.mobile.proto.ServerMessage
import dev.trek.mobile.proto.wireJson
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The card on the wire: read leniently, and its buttons sent as the computer reads them. */
class CardProtocolTest {
    private fun card(json: String): RemoteCard? {
        val text = """{"type":"item","thread_id":"t","item":{"id":"i9","seq":3,"kind":"card","card":$json}}"""
        return (ServerMessage.decode(text) as ServerMessage.ItemUpdate).item.card
    }

    @Test fun aFullCardReads() {
        val c = card(
            """{"key":"k","kind":"pr","phase":"ready","title":"Fix it","number":128,"url":"https://x/pull/128","head":"feat/x","base":"main",
               "repo":"o/r","commits":3,"history":[{"title":"One","oid":"abc123","author":"You","committed_ms":5}],"added":10,"removed":2,
               "checks":[{"name":"clippy","state":"pass"}],"conflicts":["a.rs"],"resolved":["b.rs"],"resolving":true,"merging":true,
               "branch_deleted":true,"step":"s","version":"1.0","channel":"nightly","stages":[{"label":"Build","state":"running","started_ms":7}],
               "subject":"sub","event":"push","created_ms":1,"phase_at_ms":2,"started_ms":3,"ended_ms":4,"actions":["merge"],"notes_url":"https://n"}""",
        )!!
        assertEquals(CardKind.PR, c.kind)
        assertEquals(CardPhase.READY, c.phase)
        assertEquals(128L, c.number)
        assertEquals("abc123", c.history.single().oid)
        assertEquals(5L, c.history.single().committedMs)
        assertEquals(CheckState.PASS, c.checks.single().state)
        assertTrue(c.resolving && c.merging && c.branchDeleted)
        assertEquals(7L, c.stages.single().startedMs)
        assertEquals(listOf(CardAction.MERGE), c.actions)
        assertEquals("https://n", c.notesUrl)
        // And back out the same.
        assertEquals(c, RemoteCard.read(c.toJson()))
    }

    @Test fun missingFieldsGetTheirDefaults() {
        val c = card("{}")!!
        assertEquals(CardKind.PR, c.kind)
        assertEquals(CardPhase.CREATING, c.phase)
        assertEquals("", c.title)
        assertNull(c.number)
        assertTrue(c.checks.isEmpty() && c.actions.isEmpty())
        assertEquals(0L, c.createdMs)
    }

    @Test fun unknownValuesGetTheFallback() {
        val c = card("""{"kind":"deploy","phase":"teleporting","checks":[{"name":"a","state":"neutral"}],"actions":["merge","launch"]}""")!!
        assertEquals(CardKind.OTHER, c.kind)
        assertEquals(CardPhase.OTHER, c.phase)
        assertEquals("Updated", c.phase.label)
        assertEquals(CheckState.SKIPPED, c.checks.single().state)
        assertEquals(listOf(CardAction.MERGE), c.actions)
    }

    @Test fun aBadListElementIsLeftOut() {
        val c = card(
            """{"checks":[{"name":"a","state":"pass"},{"state":"pass"},7,{"name":"b","state":"fail"}],
               "stages":[{"label":"x"},{"label":"Build","state":"pass"}],"history":[{"title":"t"},{"title":"t","oid":"o"}],
               "conflicts":["a.rs",3,"b.rs"]}""",
        )!!
        assertEquals(listOf("a", "b"), c.checks.map { it.name })
        assertEquals(listOf("Build"), c.stages.map { it.label })
        assertEquals(listOf("o"), c.history.map { it.oid })
        assertEquals(listOf("a.rs", "b.rs"), c.conflicts)
    }

    @Test fun aFieldOfTheWrongTypeGetsItsDefault() {
        val c = card("""{"number":"128","title":5,"phase":5,"resolving":"yes","checks":{"a":1},"created_ms":"soon"}""")!!
        assertNull(c.number)
        assertEquals(CardPhase.CREATING, c.phase)
        assertEquals("", c.title)
        assertEquals(false, c.resolving)
        assertTrue(c.checks.isEmpty())
        assertEquals(0L, c.createdMs)
    }

    @Test fun aCardThatIsntAnObjectLeavesItsItemOut() {
        val text = """{"type":"transcript","thread_id":"t","seq":2,"items":[
            {"id":"i1","kind":"card","card":"pr"},{"id":"i2","kind":"assistant","text":"hi"}]}"""
        val t = ServerMessage.decode(text) as ServerMessage.Transcript
        assertEquals(listOf("i2"), t.items.map { it.id })
    }

    @Test fun cardActionIsSentAsTheComputerReadsIt() {
        val o = wireJson.parseToJsonElement(ClientMessage.CardActionRequest("t1", "https://x/pull/1", CardAction.RERUN).encode("5")).jsonObject
        assertEquals("card_action", o["type"]!!.jsonPrimitive.content)
        assertEquals("5", o["id"]!!.jsonPrimitive.content)
        assertEquals("t1", o["thread_id"]!!.jsonPrimitive.content)
        assertEquals("https://x/pull/1", o["key"]!!.jsonPrimitive.content)
        assertEquals("rerun", o["action"]!!.jsonPrimitive.content)
    }

    @Test fun theDemosButtonsMoveItsCardsOn() {
        assertEquals("pr-merging", DemoCards.after(CardAction.MERGE, "pr-ready"))
        assertEquals("pr-resolving", DemoCards.after(CardAction.RESOLVE, "pr-conflicted"))
        assertEquals("run-running", DemoCards.after(CardAction.RERUN, "run-failed"))
        assertNull(DemoCards.after(CardAction.MERGE, "pr-checking"))
        // Every state the demo holds is a card of its own family, with the buttons that state offers.
        for (s in DemoCards.states) {
            val c = DemoCards.card(s, 0)
            assertEquals(s, DemoCards.family(s), c.kind.wire)
        }
        assertEquals(listOf(CardAction.MERGE), DemoCards.card("pr-ready", 0).actions)
    }
}
