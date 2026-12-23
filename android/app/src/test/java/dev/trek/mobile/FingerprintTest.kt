package dev.trek.mobile

import dev.trek.mobile.net.CertificatePin
import dev.trek.mobile.net.Fingerprint
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class FingerprintTest {
    private val fp = "b1380087" + "a".repeat(56)

    @Test fun sha256OfDerIsLowercaseHex() {
        // SHA-256 of "abc", the standard test vector.
        assertEquals("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad", Fingerprint.of("abc".toByteArray()))
    }

    @Test fun shortFormIsTheFirstSixteenUppercasedInFours() {
        assertEquals("B138-0087-AAAA-AAAA", Fingerprint.short(fp))
    }

    @Test fun fullTakesOnly64Hex() {
        assertEquals(fp, Fingerprint.full(fp.uppercase()))
        assertNull(Fingerprint.full(fp.dropLast(1)))
        assertNull(Fingerprint.full(fp.dropLast(1) + "g"))
    }

    @Test fun typedPrefixIgnoresCaseSpacesAndDashes() {
        assertEquals("b1380087aaaaaaaa", Fingerprint.typedPrefix("B138-0087-AAAA-AAAA"))
        assertEquals("b1380087aaaaaaaa", Fingerprint.typedPrefix(" b138 0087 aaaa aaaa "))
        assertNull(Fingerprint.typedPrefix("B138-0087"))
        assertNull(Fingerprint.typedPrefix("B138-0087-AAAA-AAAZ"))
    }

    @Test fun pinsMatchWholeOrByTheTypedPrefix() {
        assertTrue(CertificatePin.Full(fp).matches(fp))
        assertFalse(CertificatePin.Full(fp).matches("c" + fp.drop(1)))
        assertTrue(CertificatePin.Prefix("b1380087aaaaaaaa").matches(fp))
        assertFalse(CertificatePin.Prefix("b1380087aaaaaaab").matches(fp))
        // A prefix shorter than the 16 the computer shows never matches: 64 bits or nothing.
        assertFalse(CertificatePin.Prefix("b1380087").matches(fp))
    }
}
