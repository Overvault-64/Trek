package dev.trek.mobile

import android.os.Looper
import dev.trek.mobile.demo.DemoHost
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.AppModel.Companion.NEW_THREAD_DRAFT
import dev.trek.mobile.model.PickedFile
import dev.trek.mobile.store.PairingStore
import dev.trek.mobile.store.Sealer
import java.io.File
import java.nio.file.Files
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import okhttp3.OkHttpClient
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

/** Starting a thread: what becomes of the words and files it was started with. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class StartThreadTest {
    private object Plain : Sealer {
        override fun seal(plain: ByteArray) = plain
        override fun open(sealed: ByteArray) = sealed
    }

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    @After fun stop() = scope.cancel()

    private fun demo() = AppModel(PairingStore(File(Files.createTempDirectory("trek").toFile(), "p.bin"), Plain), OkHttpClient(), scope, "tests", { "Phone" })
        .also { m -> m.startDemo(); until { m.ui.value.threads.isNotEmpty() } }

    private fun until(done: () -> Boolean) {
        val end = System.currentTimeMillis() + 10_000
        while (!done()) {
            check(System.currentTimeMillis() < end) { "It took too long" }
            shadowOf(Looper.getMainLooper()).idle()
            Thread.sleep(10)
        }
    }

    private fun file(): PickedFile {
        val f = File(Files.createTempDirectory("pick").toFile(), "notes.txt").apply { writeText("Two lines\nof notes") }
        return PickedFile(f, f.name, f.length(), video = false)
    }

    private fun AppModel.start(typed: String, computer: String = DemoHost.ID) = startThread(computer, "p-trek", "claude-code", null, typed, worktree = false)

    @Test fun itsWordsAndFilesGoOnceTheComputerHasThem() {
        val model = demo()
        val held = model.attachments(NEW_THREAD_DRAFT)
        val file = file()
        held.files.add(file)
        model.keepDraft(NEW_THREAD_DRAFT, "Tidy these ")
        val id = model.start("Tidy these")
        assertTrue(held.uploading)
        assertTrue(model.starting.value!!.pending)
        until { model.starting.value?.pending == false }
        assertEquals(id, model.starting.value!!.id)
        assertTrue(model.starting.value!!.result!!.isSuccess)
        assertEquals("", model.draft(NEW_THREAD_DRAFT))
        assertTrue(held.isEmpty)
        assertFalse(held.uploading)
        assertFalse(file.file.exists())
    }

    @Test fun whatWasTypedAndPickedSinceStays() {
        val model = demo()
        val held = model.attachments(NEW_THREAD_DRAFT)
        held.files.add(file())
        model.keepDraft(NEW_THREAD_DRAFT, "First")
        model.start("First")
        model.keepDraft(NEW_THREAD_DRAFT, "Second")
        val later = file()
        held.files.add(later)
        until { model.starting.value?.pending == false }
        assertEquals("Second", model.draft(NEW_THREAD_DRAFT))
        assertEquals(listOf(later.id), held.files.map { it.id })
    }

    @Test fun nothingIsLostWhenItDoesntStart() {
        val model = demo()
        val held = model.attachments(NEW_THREAD_DRAFT)
        val file = file()
        held.files.add(file)
        model.keepDraft(NEW_THREAD_DRAFT, "Tidy these")
        model.start("Tidy these", computer = "gone")
        until { model.starting.value?.pending == false }
        assertTrue(model.starting.value!!.result!!.isFailure)
        assertEquals("Tidy these", model.draft(NEW_THREAD_DRAFT))
        assertEquals(1, held.files.size)
        assertTrue(file.file.exists())
        assertFalse(held.uploading)
    }
}
