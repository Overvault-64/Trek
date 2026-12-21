package dev.trek.mobile

import dev.trek.mobile.net.CertificatePin
import dev.trek.mobile.net.Transport
import dev.trek.mobile.store.Pairing
import dev.trek.mobile.store.PairingStore
import dev.trek.mobile.store.Sealer
import dev.trek.mobile.store.answeredAt
import java.io.File
import java.nio.file.Files
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Test

class PairingStoreTest {
    /** Stands in for the Keystore: flips every byte, so the file is never the plain JSON. */
    private object Flip : Sealer {
        override fun seal(plain: ByteArray) = ByteArray(plain.size) { (plain[it].toInt() xor 0x5A).toByte() }
        override fun open(sealed: ByteArray) = seal(sealed)
    }

    private fun pairing(id: String) = Pairing(
        hostId = id, name = "Mac $id", address = "192.168.1.20:7420",
        routes = listOf("192.168.1.20:7420", "100.101.1.2:7420"),
        transport = Transport.Tls(CertificatePin.Full("a".repeat(64))), token = "secret-token-$id",
    )

    @Test fun keepsPairingsAndADeviceIdAcrossLoads() {
        val dir = Files.createTempDirectory("trek").toFile()
        val file = File(dir, "pairings.bin")
        val a = PairingStore(file, Flip)
        val id = a.deviceId
        a.save(pairing("h1"))
        a.save(pairing("h2"))
        a.save(pairing("h1").copy(name = "Renamed"))
        val b = PairingStore(file, Flip)
        assertEquals(id, b.deviceId)
        assertEquals(listOf("h2", "h1"), b.all().map { it.hostId })
        assertEquals("Renamed", b.all().last().name)
        assertEquals(Transport.Tls(CertificatePin.Full("a".repeat(64))), b.all().first().transport)
        assertFalse(file.readText().contains("secret-token"))
        b.remove("h2")
        assertEquals(listOf("h1"), PairingStore(file, Flip).all().map { it.hostId })
    }

    @Test fun anUnreadableFileStartsAfresh() {
        val dir = Files.createTempDirectory("trek").toFile()
        val file = File(dir, "pairings.bin").apply { writeText("garbage") }
        val s = PairingStore(file, Flip)
        assertEquals(emptyList<Pairing>(), s.all())
        assertNotEquals("", s.deviceId)
        // Set aside, never written over.
        assertEquals("garbage", File(dir, "pairings.bin.unreadable").readText())
    }

    @Test fun aKeystoreHiccupDoesNotCostThePairings() {
        val dir = Files.createTempDirectory("trek").toFile()
        val file = File(dir, "pairings.bin")
        val first = PairingStore(file, Flip)
        first.save(pairing("h1"))
        val id = first.deviceId
        // Fails its first open, as a busy Keystore can.
        val flaky = object : Sealer {
            var fails = 1
            override fun seal(plain: ByteArray) = Flip.seal(plain)
            override fun open(sealed: ByteArray): ByteArray {
                if (fails-- > 0) throw IllegalStateException("keystore busy")
                return Flip.open(sealed)
            }
        }
        val again = PairingStore(file, flaky)
        assertEquals(listOf("h1"), again.all().map { it.hostId })
        assertEquals(id, again.deviceId)
    }

    @Test fun whereItAnsweredIsDialledFirstAndTheOldOneRemembered() {
        val p = pairing("h").answeredAt("100.101.1.2:7420", emptyList())
        assertEquals("100.101.1.2:7420", p.address)
        assertEquals(listOf("192.168.1.20:7420"), p.known)
        assertEquals(listOf("100.101.1.2:7420", "192.168.1.20:7420"), p.candidates)
    }
}
