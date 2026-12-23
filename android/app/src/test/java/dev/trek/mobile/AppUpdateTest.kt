package dev.trek.mobile

import dev.trek.mobile.demo.DemoHost
import dev.trek.mobile.demo.DemoSwitches
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.AppUpdate
import dev.trek.mobile.model.HostUi
import dev.trek.mobile.model.PhoneUpdate
import dev.trek.mobile.model.TrekRelease
import dev.trek.mobile.net.ConnectionState
import dev.trek.mobile.net.Transport
import dev.trek.mobile.proto.ServerMessage
import dev.trek.mobile.proto.UpdatePhone
import dev.trek.mobile.proto.wireJson
import dev.trek.mobile.store.PairingStore
import dev.trek.mobile.store.Sealer
import dev.trek.mobile.ui.UpdateWords
import java.io.File
import java.nio.file.Files
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.setMain
import kotlinx.coroutines.withTimeout
import okhttp3.OkHttpClient
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** The update card's rules, as the iPhone's tests have them (AppUpdateTests.swift). */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class AppUpdateTest {
    private val at = 1_791_000_000_000
    private val later = AppUpdate.Dismissal("0.4.28", at, "L1")
    private val hour = 3_600_000L

    @After fun reset() = DemoSwitches.reset()

    @Test fun laterHidesThatVersionForTheRestOfTheLaunch() {
        assertTrue(later.hides("0.4.28", at, "L1"))
        assertTrue(later.hides("0.4.28", at + 23 * hour, "L1"))
        assertFalse("a day later", later.hides("0.4.28", at + 24 * hour, "L1"))
        assertFalse("the next launch", later.hides("0.4.28", at + 60_000, "L2"))
        assertFalse("a newer version", later.hides("0.4.29", at + 60_000, "L1"))
    }

    @Test fun theReleaseTheComputerFoundWinsOverTheOneItRuns() {
        val found = TrekRelease("0.4.28", "Update now from the phone")
        assertEquals(found, AppUpdate.offered("0.4.27", found))
        assertEquals(TrekRelease("0.4.27"), AppUpdate.offered("0.4.27", null))
        assertNull(AppUpdate.offered(null, null))
        assertEquals(TrekRelease("0.4.27"), AppUpdate.offered("0.4.27", TrekRelease("0.4.26", "old")))
        assertEquals(TrekRelease("0.4.27"), AppUpdate.offered("0.4.27", TrekRelease("")))
    }

    @Test fun theNewestOfferNewerThanTheAppIsShown() {
        val offers = listOf("A" to "0.4.27", "B" to "0.4.28", "C" to "0.4.26").map { AppUpdate.Available(it.first, it.second) }
        assertEquals("B", AppUpdate.newest(offers, "0.4.26")?.mac)
        assertNull(AppUpdate.newest(offers, "0.4.28"))
        assertNull(AppUpdate.newest(emptyList(), "0.4.26"))
    }

    @Test fun versionsAsTrekNumbersThem() {
        assertTrue(AppUpdate.isNewer("0.4.21", "0.4.20"))
        assertTrue(AppUpdate.isNewer("0.4.100", "0.4.99"))
        assertTrue(AppUpdate.isNewer("0.4.21-nightly.20261027", "0.4.20"))
        assertFalse(AppUpdate.isNewer("0.4.21-nightly.20261027", "0.4.21"))
        assertTrue(AppUpdate.isNewer("0.4.21-beta.10", "0.4.21-beta.9"))
        assertFalse(AppUpdate.isNewer("0.4.21+7", "v0.4.21"))
        assertFalse(AppUpdate.isNewer("0.4.21", "0.4.21"))
    }

    /** A real computer's `update_phone` builds the iPhone's app: it's never offered here. */
    @Test fun onlyOneThatCanInstallThisAppOffersIt() {
        fun host(id: String) = HostUi(id, "Studio", ConnectionState.Connected("a"), Transport.Plain, "a", version = "0.4.99", platform = "macos", features = listOf(AppUpdate.FEATURE))
        assertNull(AppUpdate.available(listOf(host("studio")), "0.4.82"))
        assertNull("nor by the demo, unless it's told to", AppUpdate.available(listOf(host(DemoHost.ID)), "0.1.0"))
        DemoSwitches.release = "0.4.99"
        assertNull(AppUpdate.available(listOf(host("studio")), "0.4.82"))
        assertEquals("0.4.99", AppUpdate.available(listOf(host(DemoHost.ID)), "0.4.82")?.version)
    }

    @Test fun progressAndTheReleaseDecode() {
        fun decode(json: String) = (ServerMessage.decode(json) as ServerMessage.PhoneUpdated).update
        val building = decode("""{"type":"phone_update","state":"building","version":"0.4.28"}""")
        assertEquals(PhoneUpdate(PhoneUpdate.State.BUILDING, "0.4.28"), building)
        assertTrue(building.running)
        val failed = decode("""{"type":"phone_update","state":"failed","message":"Your Mac couldn't reach the phone"}""")
        assertEquals("Your Mac couldn't reach the phone", failed.text)
        assertFalse(failed.running)
        assertEquals(PhoneUpdate.State.UNKNOWN, decode("""{"type":"phone_update","state":"signing"}""").state)
        val snapshot = """{"type":"snapshot","threads":[],"projects":[],"agents":[]"""
        assertEquals(TrekRelease("0.4.28", "Faster"), (ServerMessage.decode("$snapshot,\"release\":{\"version\":\"0.4.28\",\"note\":\"Faster\"}}") as ServerMessage.Snapshot).release)
        assertNull((ServerMessage.decode("$snapshot}") as ServerMessage.Snapshot).release)
    }

    @Test fun theRequestNamesTheVersion() {
        assertEquals(wireJson.parseToJsonElement("""{"type":"update_phone","id":"7","version":"0.4.28"}"""), wireJson.parseToJsonElement(UpdatePhone("0.4.28").encode("7")))
        assertEquals(wireJson.parseToJsonElement("""{"type":"update_phone"}"""), wireJson.parseToJsonElement(UpdatePhone(null).encode(null)))
    }

    @Test fun theCardsWords() {
        val offer = AppUpdate.Available("Studio", "0.4.28", canUpdate = true)
        assertEquals("Trek 0.4.28 is available", UpdateWords.title(offer, null))
        assertEquals("Studio builds it and installs it on this phone. Trek closes while it installs.", UpdateWords.detail(offer, null))
        assertEquals("Updating to Trek 0.4.28", UpdateWords.title(offer, PhoneUpdate(PhoneUpdate.State.ASKING)))
        assertEquals("Trek 0.4.28 is installed", UpdateWords.title(offer, PhoneUpdate(PhoneUpdate.State.INSTALLED)))
        assertEquals("Trek 0.4.28 is available", UpdateWords.title(offer, PhoneUpdate(PhoneUpdate.State.FAILED)))
    }

    /** The whole way: asked for, built, failed, closed (which puts it off), in the demo. */
    @Test fun anUpdateThatFailsIsPutOffOnceClosed() = runBlocking {
        Dispatchers.setMain(Dispatchers.Unconfined)
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
        try {
            DemoSwitches.release = "0.4.83"
            DemoSwitches.updateFails = true
            val file = File(Files.createTempDirectory("trek").toFile(), "p.bin")
            val model = AppModel(PairingStore(file, Plain), OkHttpClient(), scope, "0.4.82", { "Phone" }).also { it.startDemo() }
            val offer = withTimeout(10_000) { model.ui.first { model.offeredUpdate(it) != null }.let { model.offeredUpdate(it)!! } }
            assertEquals("0.4.83", offer.version)
            model.updatePhone(offer)
            withTimeout(20_000) { model.ui.first { it.phoneUpdate?.state == PhoneUpdate.State.BUILDING } }
            withTimeout(20_000) { model.ui.first { it.phoneUpdate?.state == PhoneUpdate.State.FAILED } }
            assertEquals("still there, with why", offer.version, model.offeredUpdate()?.version)
            model.later(offer)
            assertNull(model.offeredUpdate())
            assertNull(model.ui.value.phoneUpdate)
            assertEquals("Settings still has it", offer.version, model.appUpdate()?.version)
        } finally {
            scope.cancel()
            Dispatchers.resetMain()
        }
    }

    private object Plain : Sealer {
        override fun seal(plain: ByteArray) = plain
        override fun open(sealed: ByteArray) = sealed
    }
}
