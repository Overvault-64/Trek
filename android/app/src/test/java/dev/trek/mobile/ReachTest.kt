package dev.trek.mobile

import dev.trek.mobile.net.CertificatePin
import dev.trek.mobile.net.LinkFailure
import dev.trek.mobile.net.Reach
import dev.trek.mobile.net.Transport
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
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

    @Test fun plainConnectionsGoOnlyToThisNetworkOrATailnet() {
        for (a in listOf("192.168.1.20:7420", "10.0.0.5:7420", "172.20.1.1:7420", "169.254.3.4:7420", "100.101.1.2:7420",
            "studio.local:7420", "studio.tail1234.ts.net:7420", "studio-mac:7420", "[fe80::1]:7420", "[fd12::3]:7420")) {
            assertTrue(a, dev.trek.mobile.net.Address.isLocal(a))
        }
        for (a in listOf("8.8.8.8:7420", "172.32.0.1:7420", "100.128.0.1:7420", "example.com:7420", "[2001:db8::1]:7420",
            "134744072:7420")) {
            assertFalse(a, dev.trek.mobile.net.Address.isLocal(a))
            assertNull(a, dev.trek.mobile.net.Address.url(a, encrypted = false))
        }
        assertEquals("wss://8.8.8.8:7420/", dev.trek.mobile.net.Address.url("8.8.8.8:7420", encrypted = true))
    }

    @Test fun anAddressIsJudgedByTheHostTheSocketWouldReach() {
        // Read by hand, each of these looks local; dialled, each would go somewhere else, or nowhere.
        for (a in listOf("x:y@evil.com", "studio.local@evil.com:7420", "evil.com?.local", "evil.com#.local", "evil.com/.local",
            "evil.com\\.local:7420", "192.168.1.20:7420/path", "[fe80::1%en0]:7420", "studio .local:7420")) {
            assertFalse(a, dev.trek.mobile.net.Address.isLocal(a))
            assertNull(a, dev.trek.mobile.net.Address.url(a, encrypted = false))
            assertNull(a, dev.trek.mobile.net.Address.url(a, encrypted = true))
        }
        // A port out of range isn't an address either.
        assertNull(dev.trek.mobile.net.Address.url("192.168.1.20:99999", encrypted = true))
        assertEquals("ws://[fe80::1]:7420/", dev.trek.mobile.net.Address.url("[fe80::1]:7420", encrypted = false))
        assertEquals("ws://studio.local:7420/", dev.trek.mobile.net.Address.url("Studio.local:7420", encrypted = false))
    }
}
