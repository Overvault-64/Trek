package dev.trek.mobile

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.hasTestTag
import androidx.compose.ui.test.junit4.StateRestorationTester
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextReplacement
import dev.trek.mobile.demo.DemoHost
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.store.PairingStore
import dev.trek.mobile.store.Sealer
import dev.trek.mobile.ui.NoteScreen
import dev.trek.mobile.ui.theme.TrekTheme
import java.io.File
import java.nio.file.Files
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.runBlocking
import okhttp3.OkHttpClient
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** What's written in a note survives its screen: turned, closed, or changed on the computer meanwhile. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class NoteScreenTest {
    @get:Rule val compose = createComposeRule()

    private object Plain : Sealer {
        override fun seal(plain: ByteArray) = plain
        override fun open(sealed: ByteArray) = sealed
    }

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private val model = AppModel(
        PairingStore(File(Files.createTempDirectory("trek").toFile(), "p.bin"), Plain), OkHttpClient(), scope, "test", { "Phone" },
    ).also { it.startDemo() }
    private var shown by mutableStateOf(true)

    @After fun stop() = scope.cancel()

    private fun shows(tag: String) = compose.onAllNodesWithTag(tag).fetchSemanticsNodes().isNotEmpty()
    private fun words() = compose.onNodeWithTag("note-body").fetchSemanticsNode().config.getOrNull(SemanticsProperties.EditableText)?.text
    private fun onTheComputer() = runBlocking { model.notes.read(DemoHost.ID, NOTE).body }

    /** The note open, with the cursor in it. */
    private fun write(): StateRestorationTester {
        val turning = StateRestorationTester(compose)
        turning.setContent { TrekTheme { if (shown) NoteScreen(model, DemoHost.ID, NOTE, onBack = {}) } }
        // Read, and so ready to be written in.
        compose.waitUntil(10_000) { shows("note-read") }
        compose.onNodeWithTag("note-edit").performClick()
        compose.waitUntil(10_000) { shows("note-body") }
        return turning
    }

    @Test fun turningThePhoneKeepsTheWordsAndTheCursorInThem() {
        val turning = write()
        compose.onNodeWithTag("note-body").performTextReplacement("Half a thought")
        turning.emulateSavedInstanceStateRestore()
        compose.waitUntil(10_000) { shows("note-body") }
        assertEquals("Half a thought", words())
        compose.waitUntil(10_000) { onTheComputer() == "Half a thought" }
    }

    @Test fun closedBeforeItSavedTheWordsStillReachTheComputer() {
        write()
        compose.onNodeWithTag("note-body").performTextReplacement("Written and gone")
        compose.runOnIdle { shown = false }
        compose.waitUntil(10_000) { onTheComputer() == "Written and gone" }
    }

    @Test fun anEmptyNewNoteGoesOnlyWhenItsClosed() {
        val new = runBlocking { model.notes.create(DemoHost.ID).id }
        fun kept() = runBlocking { runCatching { model.notes.read(DemoHost.ID, new) }.isSuccess }
        var open = true
        compose.setContent { TrekTheme { if (shown) NoteScreen(model, DemoHost.ID, new, onBack = {}, isOpen = { open }) } }
        compose.waitUntil(10_000) { shows("note-body") }
        // Another tab, and back.
        compose.runOnIdle { shown = false }
        compose.waitForIdle()
        assertTrue(kept())
        compose.runOnIdle { shown = true }
        compose.waitUntil(10_000) { shows("note-body") }
        compose.runOnIdle { open = false; shown = false }
        compose.waitUntil(10_000) { !kept() }
    }

    @Test fun aPhotoThatArrivesAfterATurnIsPutInTheNote() {
        val turning = write()
        val photo = CompletableDeferred<String>()
        model.notes.addPhoto(DemoHost.ID, NOTE) { photo.await() }
        turning.emulateSavedInstanceStateRestore()
        photo.complete("AAAA")
        compose.waitUntil(10_000) { words()?.contains("![") == true }
        assertEquals(1, words()!!.split("![").size - 1)
    }

    @Test fun aChangeOnTheComputerAsksWhichToKeep() {
        write()
        runBlocking { model.ask(DemoHost.ID, ClientMessage.SaveNote(NOTE, "Theirs", null)) }
        compose.onNodeWithTag("note-body").performTextReplacement("Mine")
        compose.waitUntil(10_000) { compose.onAllNodes(hasTestTag("keep-mine")).fetchSemanticsNodes().isNotEmpty() }
        assertEquals("Theirs", onTheComputer())
        compose.onNodeWithTag("keep-mine").performClick()
        compose.waitUntil(10_000) { onTheComputer() == "Mine" }
        assertTrue(words() == "Mine")
    }

    private companion object {
        const val NOTE = "n-ideas"
    }
}
