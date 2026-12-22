package dev.trek.mobile

import dev.trek.mobile.demo.DemoHost
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.NoteReply
import dev.trek.mobile.proto.NotesReply
import dev.trek.mobile.store.PairingStore
import dev.trek.mobile.store.Sealer
import java.io.File
import java.nio.file.Files
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.cancel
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

    private suspend fun open(id: String) =
        model.ask(DemoHost.ID, ClientMessage.GetNote(id)).read<NoteReply>().note.also { model.noteOpened(DemoHost.ID, it, fresh = true) }

    @Test fun savesSentTogetherGoOneAfterAnotherWithoutConflict() = runBlocking {
        withTimeout(10_000) {
            open("n-1")
            // Typing on while a save is out: the second must go from the first one's version.
            val saves = listOf("one", "one two", "one two three").map { body ->
                async { model.saveNote(DemoHost.ID, "n-1", body) }
            }
            saves.awaitAll()
            assertEquals("one two three", open("n-1").body)
        }
    }

    @Test fun aChangeOnTheComputerMeanwhileIsAConflict() = runBlocking {
        withTimeout(10_000) {
            val first = open("n-2")
            model.saveNote(DemoHost.ID, "n-2", "Changed on the computer")
            // This screen still holds the version it opened.
            model.noteOpened(DemoHost.ID, first, fresh = true)
            try {
                model.saveNote(DemoHost.ID, "n-2", "Mine")
                fail("expected a conflict")
            } catch (e: RequestFailed) {
                assertEquals("conflict", e.code)
            }
            assertEquals("Mine", model.saveNote(DemoHost.ID, "n-2", "Mine", force = true).body)
        }
    }

    @Test fun deletingANoteIsAnAckNotAnError() = runBlocking {
        withTimeout(10_000) {
            model.tell(DemoHost.ID, ClientMessage.DeleteNote("n-1"))
            val left = model.ask(DemoHost.ID, ClientMessage.Notes).read<NotesReply>().notes
            assertTrue(left.none { it.id == "n-1" })
        }
    }
}
