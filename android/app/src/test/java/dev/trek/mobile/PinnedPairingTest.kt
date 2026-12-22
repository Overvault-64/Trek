package dev.trek.mobile

import dev.trek.mobile.net.CertificatePin
import dev.trek.mobile.net.ConnectionState
import dev.trek.mobile.net.Fingerprint
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.net.Timings
import dev.trek.mobile.net.TrekConnection
import dev.trek.mobile.net.Transport
import dev.trek.mobile.proto.HostInfo
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.runBlocking
import dev.trek.mobile.proto.ClientMessage
import okhttp3.OkHttpClient
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import okhttp3.tls.HandshakeCertificates
import okhttp3.tls.HeldCertificate
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/**
 * Pairing over real TLS with a self-signed certificate, as the computer serves it: the pin is the
 * whole trust decision, and nothing of ours reaches a server whose certificate doesn't match.
 */
class PinnedPairingTest {
    private lateinit var server: MockWebServer
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private val http = OkHttpClient()
    private val fast = Timings(dialTimeoutMs = 3_000, backoffMs = listOf(200), redialAfterDropMs = 100, pingEveryMs = 60_000)

    private val macCert = HeldCertificate.Builder().commonName("Trek").build()
    private val macFp = Fingerprint.of(macCert.certificate.encoded)
    private val impostor = HeldCertificate.Builder().commonName("Trek").build()

    /** What the fake computer heard, frame by frame. */
    private val heard = LinkedBlockingQueue<String>()

    @Before fun setUp() {
        server = MockWebServer()
    }

    @After fun tearDown() {
        scope.cancel()
        server.shutdown()
    }

    private fun serve(cert: HeldCertificate, closeAfterReply: Boolean = false, closeOn: (String) -> Boolean = { false }, reply: (String) -> String?) {
        val certs = HandshakeCertificates.Builder().heldCertificate(cert).build()
        server.useHttps(certs.sslSocketFactory(), false)
        repeat(8) {
            server.enqueue(MockResponse().withWebSocketUpgrade(object : WebSocketListener() {
                override fun onMessage(webSocket: WebSocket, text: String) {
                    heard.add(text)
                    reply(text)?.let { webSocket.send(it) }
                    if (closeAfterReply || closeOn(text)) webSocket.close(1000, null)
                }
                override fun onOpen(webSocket: WebSocket, response: Response) {}
            }))
        }
        server.start()
    }

    private val address get() = "127.0.0.1:${server.port}"

    private class Seen : TrekConnection.Listener {
        val states = CopyOnWriteArrayList<ConnectionState>()
        val paired = LinkedBlockingQueue<Transport>()
        override fun onState(state: ConnectionState) { states.add(state) }
        override fun onPaired(token: String, host: HostInfo, transport: Transport, address: String, routes: List<String>) { paired.add(transport) }
        fun waitFor(ms: Long = 5_000, test: (ConnectionState) -> Boolean): ConnectionState? {
            val end = System.currentTimeMillis() + ms
            while (System.currentTimeMillis() < end) {
                states.lastOrNull()?.takeIf(test)?.let { return it }
                Thread.sleep(20)
            }
            return null
        }
    }

    private val pairedReply = """{"type":"paired","re":"hello","protocol":1,"token":"tok","host":{"id":"h1","name":"Mac","version":"0.4.82"},"routes":[]}"""

    private fun pairing(pin: CertificatePin, seen: Seen) = TrekConnection(
        base = http, parent = scope,
        auth = TrekConnection.Auth.Pair("K7Q2-9XMV", "DEV1", "Pixel"),
        transport = Transport.Tls(pin),
        candidates = { listOf(address) },
        appVersion = "0.1.0", listener = seen, timings = fast,
    )

    @Test fun theRightCertificatePairsAndPairIsTheFirstThingSent() {
        serve(macCert) { if (it.contains("\"pair\"")) pairedReply else null }
        val seen = Seen()
        pairing(CertificatePin.Full(macFp), seen).start()
        run { val ok = seen.waitFor { it is ConnectionState.Connected } != null; assertTrue("states: ${seen.states}", ok) }
        val first = heard.poll(2, TimeUnit.SECONDS)!!
        assertTrue(first.contains("\"type\":\"pair\""))
        assertTrue(first.contains("\"code\":\"K7Q2-9XMV\""))
        assertTrue(first.contains("\"platform\":\"android\""))
        assertEquals(Transport.Tls(CertificatePin.Full(macFp)), seen.paired.poll(2, TimeUnit.SECONDS))
    }

    @Test fun anotherCertificateNeverSeesTheCode() {
        serve(impostor) { pairedReply }
        val seen = Seen()
        pairing(CertificatePin.Full(macFp), seen).start()
        val end = seen.waitFor { it is ConnectionState.Unauthorized } as ConnectionState.Unauthorized?
        assertTrue("stopped with ${seen.states}", end != null)
        assertTrue(end!!.text.contains(Fingerprint.short(Fingerprint.of(impostor.certificate.encoded))))
        assertTrue(end.text.contains("Nothing was sent"))
        // The TLS handshake failed, so not even the HTTP upgrade went out.
        assertEquals(0, server.requestCount)
        assertNull(heard.poll(300, TimeUnit.MILLISECONDS))
    }

    @Test fun typedPairingPinsSixteenThenKeepsTheWholeFingerprint() {
        serve(macCert) { if (it.contains("\"pair\"")) pairedReply else null }
        val seen = Seen()
        val conn = pairing(CertificatePin.Prefix(macFp.take(16)), seen)
        conn.start()
        assertEquals(Transport.Tls(CertificatePin.Full(macFp)), seen.paired.poll(5, TimeUnit.SECONDS))
        assertEquals(Transport.Tls(CertificatePin.Full(macFp)), conn.transport)
    }

    @Test fun aPairedComputerWithANewCertificateStopsAsIdentityChanged() {
        serve(impostor) { """{"type":"welcome","re":"hello","protocol":1,"host":{"id":"h1","name":"Mac"}}""" }
        val seen = Seen()
        TrekConnection(
            base = http, parent = scope,
            auth = TrekConnection.Auth.Hello("DEV1", "tok"),
            transport = Transport.Tls(CertificatePin.Full(macFp)),
            candidates = { listOf(address) },
            appVersion = "0.1.0", listener = seen, timings = fast,
        ).start()
        val s = seen.waitFor { it is ConnectionState.IdentityChanged } as ConnectionState.IdentityChanged?
        assertTrue("states: ${seen.states}", s != null)
        assertEquals(Fingerprint.short(macFp), s!!.paired)
        assertEquals(0, server.requestCount)
    }

    @Test fun aPairingToAnAddressThatCantBeDialledEndsAtOnceWithTheReason() {
        val seen = Seen()
        TrekConnection(
            base = http, parent = scope,
            auth = TrekConnection.Auth.Pair("K7Q2-9XMV", "DEV1", "Pixel"),
            transport = Transport.Tls(CertificatePin.Full(macFp)),
            candidates = { listOf("192.168.1.20:99999") },
            appVersion = "0.1.0", listener = seen, timings = fast.copy(pairDeadlineMs = 60_000),
        ).start()
        val s = seen.waitFor { it is ConnectionState.Refused } as ConnectionState.Refused?
        assertTrue("states: ${seen.states}", s != null)
        assertTrue(s!!.text, s.text.contains("192.168.1.20:99999"))
    }

    @Test fun aBadAddressBesideAGoodOneIsSkipped() {
        serve(macCert) { if (it.contains("\"hello\"")) """{"type":"welcome","re":"hello","protocol":1,"host":{"id":"h1","name":"Mac"}}""" else null }
        val seen = Seen()
        TrekConnection(
            base = http, parent = scope,
            auth = TrekConnection.Auth.Hello("DEV1", "tok"),
            transport = Transport.Tls(CertificatePin.Full(macFp)),
            candidates = { listOf("192.168.1.20:99999", address) },
            appVersion = "0.1.0", listener = seen, timings = fast,
        ).start()
        run { val ok = seen.waitFor { it is ConnectionState.Connected } != null; assertTrue("states: ${seen.states}", ok) }
    }

    @Test fun aMessageCutOffByADropSaysToCheckBeforeSendingAgain() {
        serve(macCert, closeOn = { it.contains("\"type\":\"send\"") }) {
            if (it.contains("\"hello\"")) """{"type":"welcome","re":"hello","protocol":1,"host":{"id":"h1","name":"Mac"}}""" else null
        }
        val seen = Seen()
        val conn = TrekConnection(
            base = http, parent = scope,
            auth = TrekConnection.Auth.Hello("DEV1", "tok"),
            transport = Transport.Tls(CertificatePin.Full(macFp)),
            candidates = { listOf(address) },
            appVersion = "0.1.0", listener = seen, timings = fast, name = { "Studio" },
        )
        conn.start()
        run { val ok = seen.waitFor { it is ConnectionState.Connected } != null; assertTrue("states: ${seen.states}", ok) }
        val failed = runCatching { runBlocking { conn.request(ClientMessage.Send("t1", "Run the tests", null), 5_000) } }.exceptionOrNull()
        assertTrue("got: $failed", failed is RequestFailed)
        assertEquals(RequestFailed.UNSURE, (failed as RequestFailed).code)
        assertTrue(failed.message!!, failed.message!!.contains("Check that it went through before trying again"))
        // The computer did get it: sent once, and not again by itself.
        assertEquals(1, heard.count { it.contains("\"type\":\"send\"") })
    }

    @Test fun helloIsSentAndWelcomeConnects() {
        serve(macCert) { if (it.contains("\"hello\"")) """{"type":"welcome","re":"hello","protocol":1,"host":{"id":"h1","name":"Mac"}}""" else null }
        val seen = Seen()
        TrekConnection(
            base = http, parent = scope,
            auth = TrekConnection.Auth.Hello("DEV1", "tok"),
            transport = Transport.Tls(CertificatePin.Full(macFp)),
            candidates = { listOf("127.0.0.1:1", address) },
            appVersion = "0.1.0", listener = seen, timings = fast,
        ).start()
        run { val ok = seen.waitFor { it is ConnectionState.Connected } != null; assertTrue("states: ${seen.states}", ok) }
        val first = heard.poll(2, TimeUnit.SECONDS)!!
        assertTrue(first.contains("\"type\":\"hello\""))
    }

    @Test fun aPairingTheComputerTurnsDownStopsAndSendsTheCodeOnce() {
        serve(macCert) { """{"type":"error","re":"hello","code":"host_error","message":"Couldn't save the paired device."}""" }
        val seen = Seen()
        pairing(CertificatePin.Full(macFp), seen).start()
        val s = seen.waitFor { it is ConnectionState.Refused } as ConnectionState.Refused?
        assertEquals("Couldn't save the paired device.", s?.text)
        Thread.sleep(800)
        assertEquals(1, heard.size)
        assertTrue(seen.states.last() is ConnectionState.Refused)
    }

    @Test fun aHeldPhoneBacksOffAndKeepsTheComputersReason() {
        serve(macCert, closeAfterReply = true) {
            """{"type":"error","re":"hello","code":"host_error","message":"Trek isn't sure this device is yours."}"""
        }
        val seen = Seen()
        TrekConnection(
            base = http, parent = scope,
            auth = TrekConnection.Auth.Hello("DEV1", "tok"),
            transport = Transport.Tls(CertificatePin.Full(macFp)),
            candidates = { listOf(address) },
            appVersion = "0.1.0", listener = seen,
            timings = fast.copy(backoffMs = listOf(200, 400, 800, 1600), redialAfterDropMs = 50),
        ).start()
        run { val ok = seen.waitFor { it is ConnectionState.Refused } != null; assertTrue("states: ${seen.states}", ok) }
        Thread.sleep(1_500)
        // 200, 400 and 800 ms apart: four tries at most, where a fixed redial would make dozens.
        assertTrue("hellos: ${heard.size}", heard.size in 2..4)
        val after = seen.states.dropWhile { it !is ConnectionState.Refused }
        assertTrue("states: ${seen.states}", after.none { it is ConnectionState.Searching })
    }

    @Test fun aRoundWithNoAddressItCanDialTriesAgainLater() {
        val seen = Seen()
        TrekConnection(
            base = http, parent = scope,
            auth = TrekConnection.Auth.Hello("DEV1", "tok"),
            transport = Transport.Tls(CertificatePin.Full(macFp)),
            candidates = { listOf("fe80::1%en0") },
            appVersion = "0.1.0", listener = seen, timings = fast,
        ).start()
        val s = seen.waitFor { it is ConnectionState.Searching && it.detail.contains("isn't answering") }
        assertTrue("states: ${seen.states}", s != null)
    }

    @Test fun aRevokedDeviceStopsAndSaysPairAgain() {
        serve(macCert) { """{"type":"error","re":"hello","code":"unauthorized","message":"Unknown device"}""" }
        val seen = Seen()
        TrekConnection(
            base = http, parent = scope,
            auth = TrekConnection.Auth.Hello("DEV1", "tok"),
            transport = Transport.Tls(CertificatePin.Full(macFp)),
            candidates = { listOf(address) },
            appVersion = "0.1.0", listener = seen, timings = fast,
        ).start()
        val s = seen.waitFor { it is ConnectionState.Unauthorized } as ConnectionState.Unauthorized?
        assertTrue(s!!.text.contains("Pair again"))
    }

    @Test fun aComputerThatOpensAndNeverAnswersIsGivenUpOn() {
        serve(macCert) { null }
        val seen = Seen()
        TrekConnection(
            base = http, parent = scope,
            auth = TrekConnection.Auth.Hello("DEV1", "tok"),
            transport = Transport.Tls(CertificatePin.Full(macFp)),
            candidates = { listOf(address) },
            appVersion = "0.1.0", listener = seen,
            timings = fast.copy(authTimeoutMs = 300, backoffMs = listOf(200)),
        ).start()
        // Opened, sent hello, heard nothing: it hangs up and dials again, rather than waiting for ever.
        Thread.sleep(1_500)
        assertTrue("hellos: ${heard.size}", heard.size >= 2)
    }

    @Test fun aPairingThatReachesNothingEndsWithTheReason() {
        val seen = Seen()
        TrekConnection(
            base = http, parent = scope,
            auth = TrekConnection.Auth.Pair("K7Q2-9XMV", "DEV1", "Pixel"),
            transport = Transport.Tls(CertificatePin.Full(macFp)),
            // A mistyped address: nothing listens there.
            candidates = { listOf("127.0.0.1:1") },
            appVersion = "0.1.0", listener = seen,
            timings = fast.copy(pairDeadlineMs = 600, backoffMs = listOf(100)),
        ).start()
        val s = seen.waitFor(3_000) { it is ConnectionState.Refused } as ConnectionState.Refused?
        assertTrue("states: ${seen.states}", s?.text?.startsWith("Couldn't reach") == true)
    }
}
