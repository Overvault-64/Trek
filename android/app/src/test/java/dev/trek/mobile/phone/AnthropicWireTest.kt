package dev.trek.mobile.phone

import dev.trek.mobile.proto.wireJson
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

class AnthropicWireTest {
    @Test fun theStreamKeepsTextThinkingAndItsSignature() {
        val s = AnthropicStream()
        fun feed(json: String) = s.take("", json)
        feed("""{"type":"message_start","message":{"usage":{"input_tokens":5,"cache_read_input_tokens":20}}}""")
        feed("""{"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":""}}""")
        assertEquals(listOf(PhoneEvent.Reasoning("Hmm")), feed("""{"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"Hmm"}}"""))
        feed("""{"type":"content_block_delta","index":0,"delta":{"type":"signature_delta","signature":"sig"}}""")
        feed("""{"type":"content_block_start","index":1,"content_block":{"type":"text","text":""}}""")
        assertEquals(listOf(PhoneEvent.Text("Hi")), feed("""{"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":"Hi"}}"""))
        feed("""{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":7}}""")
        val done = feed("""{"type":"message_stop"}""").first() as PhoneEvent.Done
        assertEquals(listOf(25, 7), listOf(done.input, done.output))
        assertFalse(done.refused)
        assertTrue(s.finished)
        assertEquals(
            wireJson.parseToJsonElement("""[{"type":"thinking","thinking":"Hmm","signature":"sig"},{"type":"text","text":"Hi"}]"""),
            wireJson.parseToJsonElement(done.raw!!),
        )
    }

    @Test fun anOverloadedStreamSaysSo() {
        assertThrows(PhoneProviderError::class.java) {
            AnthropicStream().take("error", """{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}""")
        }
    }

    @Test fun theRequestIsTheMacsWithoutTools() {
        val picture = Picture(byteArrayOf(1, 2, 3), "image/png")
        val body = AnthropicProvider.body(PhoneAsk("claude-opus-5-5", null, "Be brief.", listOf(
            PhoneMessage(PhoneMessage.Role.USER, "look", listOf(picture)),
            PhoneMessage(PhoneMessage.Role.ASSISTANT, "ok", raw = """[{"type":"text","text":"ok"}]"""),
            PhoneMessage(PhoneMessage.Role.USER, "more"),
        )))
        assertEquals("claude-opus-5-5", body["model"]?.jsonPrimitive?.content)
        assertEquals("""{"type":"adaptive","display":"summarized"}""", body["thinking"].toString())
        assertEquals("""{"effort":"high"}""", body["output_config"].toString())
        assertEquals("default", body["fallbacks"]?.jsonPrimitive?.content)
        assertNull(body["tools"])
        val messages = body.getValue("messages").jsonArray.map { it.jsonObject.getValue("content").jsonArray }
        val first = messages[0].map { it.jsonObject }
        assertEquals("image", first[0]["type"]?.jsonPrimitive?.content)
        assertEquals(picture.base64, first[0].getValue("source").jsonObject["data"]?.jsonPrimitive?.content)
        assertEquals("look", first[1]["text"]?.jsonPrimitive?.content)
        assertEquals("""[{"type":"text","text":"ok"}]""", messages[1].toString())
    }

    @Test fun errorsAreSaidInWords() {
        assertTrue("refused the API key" in AnthropicProvider.explain(401, ""))
        assertTrue("overloaded" in AnthropicProvider.explain(529, ""))
        assertEquals("bad model", AnthropicProvider.explain(400, """{"error":{"message":"bad model"}}"""))
    }
}
