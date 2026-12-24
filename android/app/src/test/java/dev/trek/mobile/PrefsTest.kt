package dev.trek.mobile

import dev.trek.mobile.proto.Access
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.Consult
import dev.trek.mobile.proto.ModelOption
import dev.trek.mobile.proto.ServerMessage
import dev.trek.mobile.proto.effortLabel
import dev.trek.mobile.proto.wireJson
import dev.trek.mobile.ui.consultEffort
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class PrefsTest {
    private fun obj(s: String): JsonObject = wireJson.parseToJsonElement(s).jsonObject

    @Test fun aPrefsChangeSendsOnlyWhatChanged() {
        val o = obj(ClientMessage.SetPrefs("t1", plan = true).encode("7"))
        assertEquals(setOf("type", "id", "thread_id", "plan"), o.keys)
        assertEquals("\"set_prefs\"", o["type"].toString())
        assertEquals("true", o["plan"].toString())
        val m = obj(ClientMessage.SetPrefs("t1", agent = "codex", model = "gpt-5").encode(null))
        assertEquals("\"codex\"", m["agent"].toString())
        assertEquals("\"gpt-5\"", m["model"].toString())
        assertFalse("effort" in m)
    }

    @Test fun consultRidesWithTheMessageOnlyWhenSomeoneIsPicked() {
        val none = obj(ClientMessage.Send("t1", "hi", null, Consult()).encode("1"))
        assertFalse("consult" in none)
        val o = obj(ClientMessage.Send("t1", "hi", null, Consult(listOf("codex/gpt-5/high"), "arena", implement = false)).encode("1"))
        val c = o["consult"]!!.jsonObject
        assertEquals("[\"codex/gpt-5/high\"]", c["with"].toString())
        assertEquals("\"arena\"", c["style"].toString())
        assertEquals("\"report\"", c["then"].toString())
    }

    @Test fun noAccessReadsAsAcceptEditsAndEffortsHaveWords() {
        assertEquals(Access.AcceptEdits, Access.of(null))
        assertEquals(Access.Full, Access.of("full-access"))
        assertEquals("Extra high", effortLabel("xhigh"))
        assertEquals("Medium", effortLabel("medium"))
    }

    @Test fun aConsultantStartsAtHighOrItsHighest() {
        assertEquals("high", consultEffort(ModelOption("m", efforts = listOf("low", "high", "max"))))
        assertEquals("medium", consultEffort(ModelOption("m", efforts = listOf("low", "medium"))))
    }

    @Test fun theSnapshotSaysWhetherFullAccessIsAllowed() {
        val on = ServerMessage.decode("""{"type":"snapshot","threads":[],"projects":[],"agents":[],"full_access":true}""") as ServerMessage.Snapshot
        assertTrue(on.fullAccess)
        val off = ServerMessage.decode("""{"type":"snapshot","threads":[],"projects":[],"agents":[]}""") as ServerMessage.Snapshot
        assertFalse(off.fullAccess)
    }
}
