package dev.trek.mobile

import android.os.Looper
import dev.trek.mobile.demo.DemoHost
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.model.AppModel.Companion.NEW_THREAD_DRAFT
import dev.trek.mobile.model.DraftBook
import dev.trek.mobile.model.DraftStore
import dev.trek.mobile.model.MapPrefs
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
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

/** What's typed and not sent: kept on the phone, so it's there when the app opens again. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class DraftsTest {
    private object Plain : Sealer {
        override fun seal(plain: ByteArray) = plain
        override fun open(sealed: ByteArray) = sealed
    }

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    @After fun stop() = scope.cancel()

    private val day = 24L * 3600 * 1000

    @Test fun aBookKeepsWordsAndDropsBlanks() {
        var b = DraftBook().set("h:1", "Fix the login", now = 1)
        assertEquals("Fix the login", b.text("h:1"))
        assertSame(b, b.set("h:1", "Fix the login", now = 2))
        b = b.set("h:1", "  \n ", now = 3)
        assertNull(b.text("h:1"))
        assertTrue(b.isEmpty)
    }

    @Test fun aBookCutsLongDraftsAndKeepsTheNewest() {
        val long = "x".repeat(DraftBook.MAX_LENGTH + 10)
        assertEquals(DraftBook.MAX_LENGTH, DraftBook().set("h:1", long, now = 1).text("h:1")!!.length)
        var b = DraftBook()
        for (i in 0 until DraftBook.KEEP) b = b.set("h:$i", "draft $i", now = i.toLong())
        b = b.set("h:new", "the newest", now = 1_000)
        assertEquals(DraftBook.KEEP, b.entries.size)
        // The one left longest went.
        assertNull(b.text("h:0"))
        assertEquals("draft 1", b.text("h:1"))
        assertEquals("the newest", b.text("h:new"))
    }

    @Test fun aBookForgetsOldDraftsAndAnUnpairedComputers() {
        val b = DraftBook().set("a:1", "old", now = 0).set("a:2", "new", now = 40 * day).set("b:1", "other", now = 40 * day)
        val pruned = b.prune(now = 40 * day)
        assertNull(pruned.text("a:1"))
        assertEquals("new", pruned.text("a:2"))
        val left = pruned.forget("a")
        assertNull(left.text("a:2"))
        assertEquals("other", left.text("b:1"))
    }

    @Test fun theStoreIsReadAgainAtTheNextLaunch() {
        val prefs = MapPrefs()
        var now = 10 * day
        val first = DraftStore(prefs, now = { now })
        first.set("h:1", "Half a thought")
        first.set(NEW_THREAD_DRAFT, "A new idea")
        first.set("h:2", "Sent already")
        first.clear("h:2")
        assertEquals(mapOf("h:1" to "Half a thought", NEW_THREAD_DRAFT to "A new idea"), DraftStore(prefs, now = { now }).all())
        // A month untouched: gone, and gone from the phone too.
        now += 31 * day
        assertEquals(emptyMap<String, String>(), DraftStore(prefs, now = { now }).all())
        assertNull(prefs.string("drafts"))
    }

    @Test fun aStoreWithAScopeWritesAMomentLaterOrWhenFlushed() {
        val prefs = MapPrefs()
        val store = DraftStore(prefs, scope)
        store.set("h:1", "typing")
        assertNull(prefs.string("drafts"))
        store.flush()
        assertEquals("typing", DraftStore(prefs).text("h:1"))
        store.set("h:1", "typing on")
        val end = System.currentTimeMillis() + 5_000
        while (DraftStore(prefs).text("h:1") != "typing on") {
            check(System.currentTimeMillis() < end) { "It was never written" }
            Thread.sleep(20)
        }
    }

    private fun model(prefs: MapPrefs) = AppModel(
        PairingStore(File(Files.createTempDirectory("trek").toFile(), "p.bin"), Plain), OkHttpClient(), scope, "tests", { "Phone" },
        draftStore = DraftStore(prefs),
    )

    @Test fun aThreadsDraftIsThereWhenTheAppOpensAgain() {
        val prefs = MapPrefs()
        val before = model(prefs)
        before.keepDraft("h:t1", "Where was I")
        before.keepDraft(NEW_THREAD_DRAFT, "Start with tests")
        val after = model(prefs)
        assertEquals("Where was I", after.draft("h:t1"))
        assertEquals("Start with tests", after.draft(NEW_THREAD_DRAFT))
        // Sent: the composer empties, and so does what's kept.
        after.keepDraft("h:t1", "")
        assertEquals("", model(prefs).draft("h:t1"))
    }

    @Test fun wordsTypedUnderASecretsCardStayOffThePhone() {
        val prefs = MapPrefs()
        val m = model(prefs)
        m.keepDraft("h:t1", "Kept")
        m.keepDraft("h:t1", "Kept and hunter2", secret = true)
        // The card went: still not written, till the box is emptied.
        m.keepDraft("h:t1", "Kept and hunter2 more")
        assertEquals("Kept and hunter2 more", m.draft("h:t1"))
        assertEquals("Kept", model(prefs).draft("h:t1"))
        m.keepDraft("h:t1", "")
        m.keepDraft("h:t1", "Fresh words")
        assertEquals("Fresh words", model(prefs).draft("h:t1"))
    }

    @Test fun aSentMessageClearsItsDraftAndAnUnpairedComputersGo() {
        val prefs = MapPrefs()
        val m = model(prefs)
        m.startDemo()
        until { m.ui.value.threads.isNotEmpty() }
        val key = m.ui.value.threads.first().key
        m.keepDraft(key, "Ship it")
        assertEquals("Ship it", model(prefs).draft(key))
        // As the thread's Send does: the composer empties, the message goes.
        m.keepDraft(key, "")
        var done = false
        m.sendLater(key, "Ship it", null) { done = true }
        until { done }
        assertEquals("", model(prefs).draft(key))
        m.keepDraft(key, "Not sent yet")
        m.endDemo()
        assertEquals("", model(prefs).draft(key))
        assertTrue(DraftStore(prefs).all().keys.none { it.startsWith("${DemoHost.ID}:") })
    }

    private fun until(done: () -> Boolean) {
        val end = System.currentTimeMillis() + 10_000
        while (!done()) {
            check(System.currentTimeMillis() < end) { "It took too long" }
            shadowOf(Looper.getMainLooper()).idle()
            Thread.sleep(10)
        }
    }
}
