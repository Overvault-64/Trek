package dev.trek.mobile

import dev.trek.mobile.proto.AnswerResponse
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.QA
import dev.trek.mobile.proto.RunState
import dev.trek.mobile.proto.Section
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

class ProtocolTest {
    private fun obj(s: String): JsonObject = wireJson.parseToJsonElement(s).jsonObject

    @Test fun pairAndHelloNameAndroid() {
        val pair = obj(ClientMessage.Pair("K7Q2-9XMV", "6F1C", "Sam's Pixel", "0.1.0").encode("1"))
        assertEquals("pair", pair["type"]!!.jsonPrimitive.content)
        assertEquals("1", pair["id"]!!.jsonPrimitive.content)
        assertEquals(1, pair["protocol"]!!.jsonPrimitive.content.toInt())
        assertEquals("android", pair["platform"]!!.jsonPrimitive.content)
        assertEquals("Sam's Pixel", pair["device_name"]!!.jsonPrimitive.content)
        val hello = obj(ClientMessage.Hello("6F1C", "tok", "0.1.0").encode("2"))
        assertEquals("hello", hello["type"]!!.jsonPrimitive.content)
        assertEquals("tok", hello["token"]!!.jsonPrimitive.content)
        assertEquals("android", hello["platform"]!!.jsonPrimitive.content)
    }

    @Test fun answersAreShapedAsTheMacReadsThem() {
        val allow = obj(ClientMessage.Answer("t", "r1", AnswerResponse.Approval("allow", read = true)).encode("11"))
        assertEquals("""{"kind":"approval","decision":"allow","read":true}""", allow["response"].toString())
        val qs = obj(ClientMessage.Answer("t", "r2", AnswerResponse.Questions(listOf(QA("Scope?", "Both")))).encode("12"))
        assertEquals("""{"kind":"questions","answers":[{"question":"Scope?","answer":"Both"}]}""", qs["response"].toString())
        val plan = obj(ClientMessage.Answer("t", "r3", AnswerResponse.Plan(false, "Skip step 3")).encode("13"))
        assertEquals("""{"kind":"plan","approve":false,"feedback":"Skip step 3"}""", plan["response"].toString())
    }

    @Test fun markSeenCarriesNoId() {
        assertNull(obj(ClientMessage.MarkSeen("t").encode("x"))["id"])
    }

    @Test fun snapshotReadsEachThreadOnItsOwn() {
        val text = """
            {"type":"snapshot","future_field":1,
             "threads":[
               {"id":"01J","title":"Fix the flaky auth test","project":{"id":"p1","name":"trek-api","hue":212,"monogram":"TA"},
                "agent":{"key":"claude-code","name":"Claude Code"},"model":"claude-opus-5-5","model_label":"Opus 5.5",
                "run_state":"needs-you","needs":{"kind":"approval","text":"Run `cargo test -p auth`"},
                "section":"inbox","unseen":true,"pinned":false,"branch":"fix/auth-flake","worktree":true,
                "activity":"Running cargo test","working_since":null,"updated_at":1791020400000,"additions":42,"deletions":7,
                "something_new":{"a":1}},
               {"id":"bad","run_state":7},
               {"id":"02J","title":"Later","project":{"id":"p1","name":"trek-api","hue":212,"monogram":"TA"},
                "agent":{"key":"codex","name":"Codex"},"run_state":"a-state-from-the-future","section":"settled","updated_at":1}],
             "projects":[{"id":"p1","name":"trek-api","hue":212,"monogram":"TA","branch":"main","is_repo":true}],
             "agents":[{"key":"claude-code","name":"Claude Code","default_model":"claude-opus-5-5",
                        "models":[{"id":"claude-opus-5-5","label":"Opus 5.5"}]}]}
        """.trimIndent()
        val m = ServerMessage.decode(text) as ServerMessage.Snapshot
        assertEquals(listOf("01J", "02J"), m.threads.map { it.id })
        val t = m.threads[0]
        assertEquals(RunState.NEEDS_YOU, t.runState)
        assertEquals("approval", t.needs!!.kind)
        assertTrue(t.waitsOnYou)
        assertEquals(RunState.IDLE, m.threads[1].runState)
        assertEquals(Section.SETTLED, m.threads[1].sectionKind)
        assertEquals("Opus 5.5", m.agents[0].models[0].label)
        assertTrue(m.projects[0].is_repo)
    }

    @Test fun handshakeAndRepliesDecode() {
        val paired = ServerMessage.decode("""{"type":"paired","re":"1","protocol":1,"token":"q3t","host":{"id":"7f3c","name":"Mac","version":"0.4.82"},"routes":["192.168.1.20:7420","100.101.1.2:7420"],"features":["search"]}""")
        paired as ServerMessage.Paired
        assertEquals("q3t", paired.token)
        assertEquals("7f3c", paired.host.id)
        assertEquals(2, paired.routes.size)
        val err = ServerMessage.decode("""{"type":"error","re":"9","code":"not_found","message":"No thread 01J"}""") as ServerMessage.Error
        assertEquals("9", err.re)
        assertEquals("not_found", err.code)
        val ack = ServerMessage.decode("""{"type":"ack","re":"10","thread_id":"01K"}""") as ServerMessage.Ack
        assertEquals("01K", ack.threadId)
    }

    @Test fun unknownTypesAndJunkDontThrow() {
        assertTrue(ServerMessage.decode("""{"type":"from_the_future","re":"3"}""") is ServerMessage.Unknown)
        assertNull(ServerMessage.decode("not json"))
        assertNull(ServerMessage.decode("""{"no_type":1}"""))
        // A known type with a broken body reads as unknown, not a crash.
        assertTrue(ServerMessage.decode("""{"type":"thread"}""") is ServerMessage.Unknown)
    }

    @Test fun itemsOfEveryKindDecode() {
        val text = """{"type":"transcript","re":"7","thread_id":"01J","reset":true,"seq":118,"items":[
            {"id":"a1","seq":1,"at":1791020000000,"kind":"user","text":"The auth test is flaky","images":0},
            {"id":"a3","seq":3,"at":null,"kind":"tool","call_id":"toolu_1","tool":"read","title":"Read","detail":"src/auth/session.rs","status":"done","output":"","added":null,"removed":null},
            {"id":"a7","seq":7,"at":null,"kind":"approval","request_id":"r1","title":"Run command","detail":"rm -rf target/","state":"pending"},
            {"id":"a8","seq":8,"at":null,"kind":"question","request_id":"r2","questions":[{"header":"Scope","question":"Fix only the test?","options":[{"label":"Test only","description":"Smallest change"}],"multi":false,"secret":false}],"state":"pending","answers":null},
            {"id":"a9","seq":9,"at":null,"kind":"plan","request_id":"r3","markdown":"1. …","state":"pending"},
            {"id":"c10","seq":15,"at":1791020400000,"kind":"changes","files":[{"path":"README.md","status":"modified","added":31,"removed":54}],"added":31,"removed":54},
            {"id":"z1","seq":16,"kind":"hologram","beam":true}
        ]}"""
        val m = ServerMessage.decode(text) as ServerMessage.Transcript
        assertEquals(7, m.items.size)
        assertTrue(m.items[2].isPendingRequest)
        assertEquals("Fix only the test?", m.items[3].questions!![0].question)
        assertFalse(m.items[5].isPendingRequest)
        assertEquals("hologram", m.items[6].kind)
    }
}
