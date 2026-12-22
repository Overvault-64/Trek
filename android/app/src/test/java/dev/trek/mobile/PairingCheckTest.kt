package dev.trek.mobile

import dev.trek.mobile.model.PairingCheck
import dev.trek.mobile.model.rows
import dev.trek.mobile.net.CertificatePin
import dev.trek.mobile.net.PairingLink
import dev.trek.mobile.net.Transport
import dev.trek.mobile.proto.HostInfo
import dev.trek.mobile.proto.ThreadSummary
import dev.trek.mobile.store.Pairing
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class PairingCheckTest {
    private val fpA = "a".repeat(64)
    private val fpB = "b".repeat(64)
    private val link = PairingLink(address = "192.168.1.20:7420", code = "K7Q2-9XMV", hostId = "h1", fingerprint = fpA)
    private val host = HostInfo("h1", "Studio")
    private fun known(fp: String) =
        Pairing("h1", "Studio", "192.168.1.20:7420", transport = Transport.Tls(CertificatePin.Full(fp)), token = "t-" + fp.take(4), pairedAt = 1L)

    @Test fun theComputerTheCodeNamedIsKept() {
        assertEquals(PairingCheck.Verdict.Keep, PairingCheck.judge(link, host, Transport.Tls(CertificatePin.Full(fpA)), null))
        // The same computer paired again, with the same certificate: it simply replaces the old pairing.
        assertEquals(PairingCheck.Verdict.Keep, PairingCheck.judge(link, host, Transport.Tls(CertificatePin.Full(fpA)), known(fpA)))
    }

    @Test fun anotherComputerThanTheCodeNamedIsRefused() {
        val v = PairingCheck.judge(link, HostInfo("h2", "Studio"), Transport.Tls(CertificatePin.Full(fpA)), null)
        assertTrue(v is PairingCheck.Verdict.Refuse)
    }

    @Test fun aKnownComputerWithAnotherCertificateIsAskedAbout() {
        val v = PairingCheck.judge(link.copy(fingerprint = fpB), host, Transport.Tls(CertificatePin.Full(fpB)), known(fpA))
        assertTrue(v is PairingCheck.Verdict.Ask)
        assertEquals(known(fpA), (v as PairingCheck.Verdict.Ask).before)
        // Unencrypted before, encrypted now: asked too.
        val plain = known(fpA).copy(transport = Transport.Plain)
        assertTrue(PairingCheck.judge(link, host, Transport.Tls(CertificatePin.Full(fpA)), plain) is PairingCheck.Verdict.Ask)
    }

    @Test fun twoThreadsWithOneIdMakeOneRow() {
        val list = rows("h1", listOf(ThreadSummary("t1", title = "First"), ThreadSummary("t1", title = "Again"), ThreadSummary("t2")))
        assertEquals(listOf("h1:t1", "h1:t2"), list.map { it.key })
    }
}
