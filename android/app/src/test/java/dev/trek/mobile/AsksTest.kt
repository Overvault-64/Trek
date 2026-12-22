package dev.trek.mobile

import dev.trek.mobile.demo.DemoServerAsk
import dev.trek.mobile.model.SecretWords
import dev.trek.mobile.model.ServerAskWords
import dev.trek.mobile.model.tidied
import dev.trek.mobile.proto.AnswerResponse
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.Item
import dev.trek.mobile.proto.Needs
import dev.trek.mobile.proto.ServerMessage
import dev.trek.mobile.proto.ServerValue
import dev.trek.mobile.proto.ThreadSummary
import dev.trek.mobile.proto.carriesSecret
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** A secret and a server's question on a thread's row, and their answers (the iPhone's SecretAskTests and ServerAskTests). */
class AsksTest {
    private fun sent(m: ClientMessage) = Json.parseToJsonElement(m.encode("3")).jsonObject

    @Test fun aRowCarriesTheSecretAndTheServerQuestionAsTheComputerSendsThem() {
        val row = """{"type":"thread","thread":{"id":"t1","needs":{"kind":"question","text":"Gmail asks before “send message”. Answer it on this Mac."},
            "secret":{"request_id":"s1","name":"API_KEY","why":"To call it"},
            "server":{"request_id":"r1","lasting":true,"form":{"from":"Gmail","tool":"send_message","label":"send message","message":"Hi",
              "fields":[{"key":"c","title":"Allow?","required":true,"kind":"choice","choices":[{"value":"ALLOW_ONCE","title":"Allow once"},
                {"value":"ALWAYS","title":"Always","lasting":true},{"value":"DENY","title":"Don’t allow","no":true}]},
                {"key":"n","title":"Bunks","kind":"number","whole":true,"default":2},{"key":"q","title":"Quiet","kind":"yes_no","default":true}]}}}}"""
        val t = (ServerMessage.decode(row) as ServerMessage.Thread).thread
        assertEquals("API_KEY", t.secret?.name)
        val ask = t.server!!
        assertTrue(ask.readable)
        assertEquals("Gmail asks before “send message”", ask.form.title)
        assertEquals(listOf("ALLOW_ONCE", "ALWAYS", "DENY"), ask.form.fields[0].choices.map { it.value })
        assertEquals(ServerValue.Whole(2), ask.form.fields[1].defaultValue())
        assertEquals(ServerValue.Yes(true), ask.form.fields[2].defaultValue())
        // Tidied, the row says what's asked, not where else to answer it.
        assertEquals("Gmail asks before “send message”", t.tidied().needs?.text)
    }

    @Test fun aFieldThisAppDoesntKnowMakesAFormItCantShow() {
        val ask = DemoServerAsk.ask("form")
        assertTrue(ask.readable)
        val odd = ask.copy(form = ask.form.copy(fields = ask.form.fields + ask.form.fields[0].copy(kind = "colour")))
        assertFalse(odd.readable)
        assertNull(ThreadSummary("t", server = odd).tidied().server)
    }

    @Test fun oneChoiceIsButtonsAndAFormStartsWithItsSuggestions() {
        assertEquals("approval_choice", DemoServerAsk.ask(null).form.buttons?.key)
        val form = DemoServerAsk.ask("form").form
        assertNull(form.buttons)
        assertEquals(mapOf("bunks" to ServerValue.Whole(2), "quiet" to ServerValue.Yes(true)), form.suggested)
        assertFalse(form.complete(form.suggested))
        val filled = form.suggested + ("contact" to ServerValue.Text("a@example.com")) + ("room" to ServerValue.Text("hall"))
        assertTrue(form.complete(filled))
        // A number typed goes as a number; nothing empty goes.
        val answer = form.answer(filled + ("bunks" to ServerValue.Text(" 3 ")) + ("x" to ServerValue.Text("not asked")))
        assertEquals(JsonPrimitive(3L), answer["bunks"])
        assertNull(answer["x"])
    }

    @Test fun aChoiceKeptAtTheServerIsKnown() {
        val form = DemoServerAsk.ask("always").form
        assertTrue(form.lasts)
        assertTrue(form.picksLasting(mapOf("approval_choice" to ServerValue.Text("ALLOW_TOOL_ALWAYS"))))
        assertFalse(form.picksLasting(mapOf("approval_choice" to ServerValue.Text("ALLOW_ONCE"))))
        assertFalse(DemoServerAsk.ask(null).form.lasts)
    }

    @Test fun answersGoAsTheComputerReadsThem() {
        val secret = sent(ClientMessage.Answer("t1", "s1", AnswerResponse.Secret("v4lue")))["response"]!!.jsonObject
        assertEquals("secret", secret["kind"]!!.jsonPrimitive.content)
        assertEquals("v4lue", secret["value"]!!.jsonPrimitive.content)
        assertNull(sent(ClientMessage.Answer("t1", "s1", AnswerResponse.Secret(null)))["response"]!!.jsonObject["value"])
        // Never in a log line.
        assertFalse(ClientMessage.Answer("t1", "s1", AnswerResponse.Secret("v4lue")).toString().contains("v4lue"))
        assertTrue(ClientMessage.Answer("t1", "s1", AnswerResponse.Secret("v4lue")).carriesSecret)
        assertFalse(ClientMessage.Answer("t1", "s1", AnswerResponse.Secret(null)).carriesSecret)

        val form = DemoServerAsk.ask(null).form
        val server = sent(ClientMessage.Answer("t1", "r1", AnswerResponse.Server(form.answer(mapOf("approval_choice" to ServerValue.Text("ALLOW_ONCE"))))))["response"]!!.jsonObject
        assertEquals("server", server["kind"]!!.jsonPrimitive.content)
        assertEquals("ALLOW_ONCE", server["answer"]!!.jsonObject["approval_choice"]!!.jsonPrimitive.content)

        val rule = sent(ClientMessage.AlwaysAllow("t1", "r2", "./migrate"))
        assertEquals("always_allow", rule["type"]!!.jsonPrimitive.content)
        assertEquals("./migrate", rule["pattern"]!!.jsonPrimitive.content)
    }

    @Test fun theNoticesGiveWayToTheCards() {
        fun notice(text: String, seq: Long) = Item("n$seq", seq, kind = "notice", text = text)
        val items = listOf(
            // A request's own notice changes its words once it's over, so there's one of it, as in the iPhone's test.
            notice("Asked for OLD_KEY on this Mac.", 2),
            notice("OLD_KEY saved for this session. The agent has its file's path, not the value.", 3),
            notice("Asked for NO_KEY on this Mac.", 4),
            notice("Needs API_KEY. Enter it on this Mac.", 5),
        )
        val waiting = dev.trek.mobile.proto.SecretAsk("s", "API_KEY")
        assertEquals(listOf("OLD_KEY given", "NO_KEY not given"), SecretWords.shown(items, waiting).map { it.text })
        assertEquals(listOf("OLD_KEY given", "NO_KEY not given", "Needs API_KEY"), SecretWords.shown(items, null).map { it.text })

        val ask = DemoServerAsk.ask(null)
        val server = listOf(notice(DemoServerAsk.waiting(ask), 1), notice(DemoServerAsk.closed(ask), 2), notice(DemoServerAsk.said(ask, "Allow once"), 3))
        assertEquals(listOf(DemoServerAsk.said(ask, "Allow once")), ServerAskWords.shown(server.drop(1), null).map { it.text })
        assertEquals(1, ServerAskWords.shown(server.take(1), null).size)
        assertTrue(ServerAskWords.shown(server.take(1), ask).isEmpty())
    }

    @Test fun anOlderComputerStillNamesTheSecret() {
        val row = ThreadSummary("t", needs = Needs("question", "Needs GITHUB_TOKEN. Enter it on this PC.")).tidied()
        assertEquals("Needs GITHUB_TOKEN", row.needs?.text)
        assertEquals("GITHUB_TOKEN", row.secret?.name)
        assertEquals("", row.secret?.request_id)
    }
}
