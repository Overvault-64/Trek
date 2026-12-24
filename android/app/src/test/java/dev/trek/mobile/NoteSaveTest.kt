package dev.trek.mobile

import dev.trek.mobile.demo.DemoHost
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.NotesReply
import dev.trek.mobile.store.PairingStore
import dev.trek.mobile.store.Sealer
import java.io.File
import java.nio.file.Files
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.cancel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import okhttp3.OkHttpClient
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test

/** Saving a note against the demo computer, which checks versions as a real one does. */
class NoteSaveTest {
    private object Plain : Sealer {
        override fun seal(plain: ByteArray) = plain
        override fun open(sealed: ByteArray) = sealed
    }

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private val model = AppModel(
        PairingStore(File(Files.createTempDirectory("trek").toFile(), "p.bin"), Plain),
        OkHttpClient(), scope, "test", { "Phone" },
    ).also { it.startDemo() }

    @After fun stop() = scope.cancel()

    private val notes = model.notes
    private suspend fun open(id: String) = notes.read(DemoHost.ID, id).also { notes.adopt(DemoHost.ID, it) }

    /** The computer changes a note by itself. */
    private suspend fun change(id: String, body: String) = model.ask(DemoHost.ID, ClientMessage.SaveNote(id, body, null))

    private fun case(work: suspend () -> Unit) = runBlocking { withTimeout(10_000) { work() } }

    @Test fun savesSentTogetherGoOneAfterAnotherWithoutConflict() = case {
        open("n-release")
        // Typing on while a save is out: the second must go from the first one's version.
        coroutineScope { listOf("one", "one two", "one two three").map { async(start = CoroutineStart.UNDISPATCHED) { notes.save(DemoHost.ID, "n-release", it) } }.awaitAll() }
        assertEquals("one two three", open("n-release").body)
    }

    @Test fun aChangeOnTheComputerMeanwhileIsAConflict() = case {
        open("n-ideas")
        change("n-ideas", "Changed on the computer")
        try {
            notes.saveThrough(DemoHost.ID, "n-ideas", "Mine")
            fail("expected a conflict")
        } catch (e: RequestFailed) {
            assertEquals("conflict", e.code)
        }
        assertEquals("Changed on the computer", notes.read(DemoHost.ID, "n-ideas").body)
        // Keep mine: the computer's version is the one opened now, and the save goes over it.
        open("n-ideas")
        assertEquals("Mine", notes.save(DemoHost.ID, "n-ideas", "Mine").body)
    }

    @Test fun aSaveWhoseAnswerWasLostIsNotAConflict() = case {
        open("n-ideas")
        // The computer took it, and the phone never heard.
        change("n-ideas", "Mine")
        assertEquals("Mine", notes.save(DemoHost.ID, "n-ideas", "Mine").body)
        assertEquals("Mine too", notes.save(DemoHost.ID, "n-ideas", "Mine too").body)
    }

    @Test fun aPhotoWaitsForItsNote() = case {
        notes.addPhoto(DemoHost.ID, "n-ideas") { "AAAA" }
        val key = notes.key(DemoHost.ID, "n-ideas")
        val line = notes.photos.first { it[key] != null }.getValue(key)!!
        assertTrue(line.startsWith("![](attachments/"))
        notes.photoPlaced(DemoHost.ID, "n-ideas")
        assertTrue(notes.photos.value.isEmpty())
        // One that can't be read leaves nothing waiting.
        notes.addPhoto(DemoHost.ID, "n-ideas") { null }
        notes.photos.first { key !in it }
    }

    @Test fun aNoteLeftWithWordsUnsavedIsSavedByTheApp() = case {
        open("n-groceries")
        notes.leave(DemoHost.ID, "n-groceries", "Groceries\n\n- [ ] Tea")
        assertEquals("Groceries\n\n- [ ] Tea", notes.left(DemoHost.ID, "n-groceries") ?: notes.read(DemoHost.ID, "n-groceries").body)
        while (notes.left(DemoHost.ID, "n-groceries") != null) delay(20)
        assertEquals("Groceries\n\n- [ ] Tea", notes.read(DemoHost.ID, "n-groceries").body)
    }

    @Test fun wordsLeftDoNotGoOverAChangeOnTheComputer() = case {
        open("n-groceries")
        change("n-groceries", "Theirs")
        notes.leave(DemoHost.ID, "n-groceries", "Mine")
        while (notes.left(DemoHost.ID, "n-groceries") != null) delay(20)
        assertEquals("Theirs", notes.read(DemoHost.ID, "n-groceries").body)
    }

    @Test fun aDeletedNoteLeavesTheListAtOnceAndStaysGone() = case {
        notes.load(DemoHost.ID)
        notes.held.first { it[DemoHost.ID]?.loaded == true }
        notes.delete(DemoHost.ID, "n-release")
        assertTrue(notes.held.value.getValue(DemoHost.ID).list.none { it.id == "n-release" })
        // A list asked for before the computer had deleted it doesn't bring it back.
        notes.load(DemoHost.ID)
        notes.held.first { it[DemoHost.ID]?.loading == false }
        assertTrue(notes.held.value.getValue(DemoHost.ID).list.none { it.id == "n-release" })
        while (model.ask(DemoHost.ID, ClientMessage.Notes).read<NotesReply>().notes.any { it.id == "n-release" }) delay(20)
    }

    @Test fun theListReadsAsTheComputersDoes() = case {
        val list = model.ask(DemoHost.ID, ClientMessage.Notes).read<NotesReply>().notes
        assertEquals(listOf("Sync flow", "0.3.5 release", "Ideas", "Groceries"), list.map { it.title })
        assertEquals("From the whiteboard after standup: Whiteboard Queue sends while offline", list[0].preview)
        assertEquals("Rate limit per account and per IP Cache the dashboard query for 30 s Drop the Docker image", list[2].preview)
    }
}
