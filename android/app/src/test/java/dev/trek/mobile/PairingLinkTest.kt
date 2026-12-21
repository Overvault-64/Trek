package dev.trek.mobile

import dev.trek.mobile.net.CertificatePin
import dev.trek.mobile.net.PairingLink
import dev.trek.mobile.net.Transport
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class PairingLinkTest {
    private val fp = "b1380087" + "0123456789abcdef".repeat(3) + "01234567"

    @Test fun readsTheComputersLink() {
        val link = PairingLink.parse("trek://pair?host=192.168.1.20:7420&code=K7Q2-9XMV&name=Sam%E2%80%99s%20MacBook%20Pro&hid=7f3c&alt=100.101.1.2:7420&fp=$fp")!!
        assertEquals("192.168.1.20:7420", link.address)
        assertEquals("K7Q2-9XMV", link.code)
        assertEquals("Sam\u2019s MacBook Pro", link.name)
        assertEquals("7f3c", link.hostId)
        assertEquals(listOf("100.101.1.2:7420"), link.alternates)
        assertEquals(Transport.Tls(CertificatePin.Full(fp)), link.transport)
    }

    @Test fun aLinkWithoutFpIsPlain() {
        val link = PairingLink.parse("trek://pair?host=10.0.0.2:7420&code=AAAA-BBBB")!!
        assertNull(link.fingerprint)
        assertEquals(Transport.Plain, link.transport)
    }

    @Test fun aDamagedFpIsRefusedNotTakenForPlain() {
        assertNull(PairingLink.parse("trek://pair?host=10.0.0.2:7420&code=AAAA-BBBB&fp=abc"))
    }

    @Test fun refusesWhatIsntAPairingLink() {
        assertNull(PairingLink.parse("https://trekdesktop.com/remote/#p=xyz"))
        assertNull(PairingLink.parse("trek://thread/01J"))
        assertNull(PairingLink.parse("trek://pair?code=AAAA-BBBB"))
        assertNull(PairingLink.parse("trek://pair?host=10.0.0.2:7420"))
        assertNull(PairingLink.parse("trekx://pair?host=a:1&code=b"))
    }

    @Test fun altLeavesOutTheMainAddressAndBlanks() {
        val link = PairingLink.parse("trek://pair?host=a:1&code=c&alt=a:1,%20b:2,,c:3")!!
        assertEquals(listOf("b:2", "c:3"), link.alternates)
    }
}
