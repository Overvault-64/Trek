package dev.trek.mobile

import dev.trek.mobile.net.CertificatePin
import dev.trek.mobile.net.LinkFailure
import dev.trek.mobile.net.Reach
import dev.trek.mobile.net.Transport
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class ReachTest {
    private val pinned = Transport.Tls(CertificatePin.Full("a".repeat(64)))
    private val other = "b".repeat(64)

    @Test fun everyAddressWithAnotherCertificateMeansTheIdentityChanged() {
        val v = Reach.afterRound(mapOf("192.168.1.20:7420" to LinkFailure.Mismatch(other)), pinned, pairing = false)
        assertEquals(Reach.Verdict.IdentityChanged("BBBB-BBBB-BBBB-BBBB"), v)
    }

    @Test fun aWrongCertificateAtAnotherLocalAddressIsAnotherMachine() {
        val v = Reach.afterRound(
            mapOf("192.168.1.20:7420" to LinkFailure.Mismatch(other), "10.0.0.5:7420" to LinkFailure.Other("timed out")),
            pinned, pairing = false,
        )
        assertEquals(Reach.Verdict.Retry, v)
    }

    @Test fun theTailnetAddressIsSurelyTheComputers() {
        val v = Reach.afterRound(
            mapOf("100.101.1.2:7420" to LinkFailure.Mismatch(other), "192.168.1.20:7420" to LinkFailure.Other("timed out")),
            pinned, pairing = false,
        )
        assertTrue(v is Reach.Verdict.IdentityChanged)
    }

    @Test fun pairingStopsAtAMismatchAndSaysNothingWasSent() {
        val v = Reach.afterRound(mapOf("192.168.1.20:7420" to LinkFailure.Mismatch(other)), pinned, pairing = true)
        v as Reach.Verdict.StopPairing
        assertTrue(v.text.contains("BBBB-BBBB-BBBB-BBBB"))
        assertTrue(v.text.contains("Nothing was sent"))
    }

    @Test fun pairingNeverDowngradesWhenTlsFails() {
        val v = Reach.afterRound(mapOf("192.168.1.20:7420" to LinkFailure.NotTls), pinned, pairing = true)
        assertTrue(v is Reach.Verdict.StopPairing)
    }

    @Test fun aPairedComputerCutOffMidHandshakeIsRetried() {
        assertEquals(Reach.Verdict.Retry, Reach.afterRound(mapOf("192.168.1.20:7420" to LinkFailure.NotTls), pinned, pairing = false))
        assertEquals(Reach.Verdict.Retry, Reach.afterRound(mapOf("a:1" to LinkFailure.Other("refused")), Transport.Plain, pairing = false))
    }
}
