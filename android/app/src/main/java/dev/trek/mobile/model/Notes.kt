package dev.trek.mobile.model

import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.AddNoteImage
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.Note
import dev.trek.mobile.proto.NoteImage
import dev.trek.mobile.proto.NoteReply
import dev.trek.mobile.proto.NoteSummary
import dev.trek.mobile.proto.NotesReply
import dev.trek.mobile.proto.ServerMessage
import java.util.concurrent.ConcurrentHashMap
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

/** A computer's notes, newest first, as last told. [loaded]: it has said; [failed]: the last asking got no answer. */
data class HeldNotes(val list: List<NoteSummary> = emptyList(), val loaded: Boolean = false, val loading: Boolean = false, val failed: Boolean = false)

/** Each computer's notes: the list, the versions its open notes are at, and words a closed note left unsaved. */
class Notes(
    private val ask: suspend (hostId: String, ClientMessage) -> ServerMessage.Reply,
    private val tell: suspend (hostId: String, ClientMessage) -> Unit,
    private val name: (hostId: String) -> String,
    /** Waits until the computer is in reach: false when it isn't paired any more. */
    private val reached: suspend (hostId: String) -> Boolean,
    private val isConnected: (hostId: String) -> Boolean,
    private val later: (suspend () -> Unit) -> Unit,
    private val notice: (String, Boolean) -> Unit,
) {
    private val _held = MutableStateFlow<Map<String, HeldNotes>>(emptyMap())
    val held: StateFlow<Map<String, HeldNotes>> = _held

    /** The computer's version of each note opened, by "host/note": the next save is made from it. */
    private val open = ConcurrentHashMap<String, Note>()

    /** One save at a time for a note: a second sent before the first came back would be refused as a change on the computer. */
    private val locks = ConcurrentHashMap<String, Mutex>()

    /** What a closed note had that isn't saved yet. */
    private val left = ConcurrentHashMap<String, String>()
    private val deleted: MutableSet<String> = ConcurrentHashMap.newKeySet()

    /** Notes made here: left empty, they go again. */
    private val made: MutableSet<String> = ConcurrentHashMap.newKeySet()

    private fun key(hostId: String, id: String) = "$hostId/$id"
    private fun change(hostId: String, with: (HeldNotes) -> HeldNotes) = _held.update { it + (hostId to with(it[hostId] ?: HeldNotes())) }

    fun load(hostId: String) {
        change(hostId) { it.copy(loading = true) }
        later {
            try {
                val list = ask(hostId, ClientMessage.Notes).read<NotesReply>().notes.sortedByDescending { it.modified }
                change(hostId) { it.copy(list = list.filterNot { n -> key(hostId, n.id) in deleted }, loaded = true, loading = false, failed = false) }
            } catch (e: RequestFailed) {
                change(hostId) { it.copy(loading = false, failed = true) }
            }
        }
    }

    /** The note as the computer has it now. Its saves go on from what [adopt] last took. */
    suspend fun read(hostId: String, id: String): Note = ask(hostId, ClientMessage.GetNote(id)).read<NoteReply>().note

    /** The note's words on screen are this version's: saves are made from it. */
    fun adopt(hostId: String, note: Note) { open[key(hostId, note.id)] = note }

    /** Words on screen from before the app was closed were made on a version known only by its time. */
    fun adoptIfNone(hostId: String, note: Note) { open.putIfAbsent(key(hostId, note.id), note) }

    fun held(hostId: String, id: String): Note? = open[key(hostId, id)]
    fun left(hostId: String, id: String): String? = left[key(hostId, id)]
    fun isMade(hostId: String, id: String): Boolean = key(hostId, id) in made

    suspend fun create(hostId: String): Note {
        val note = ask(hostId, ClientMessage.CreateNote("")).read<NoteReply>().note
        adopt(hostId, note)
        made.add(key(hostId, note.id))
        load(hostId)
        return note
    }

    /**
     * Saves a note's words over the version they were made from, and returns the computer's copy. A
     * change on the computer meanwhile is a [RequestFailed] with the code `conflict`.
     */
    suspend fun save(hostId: String, id: String, body: String): Note {
        val key = key(hostId, id)
        return locks.getOrPut(key) { Mutex() }.withLock {
            val note = ask(hostId, ClientMessage.SaveNote(id, body, open[key]?.modified)).read<NoteReply>().note
            open[key] = note
            left.remove(key, body)
            change(hostId) { h -> h.copy(list = h.list.map { if (it.id == id) it.copy(title = note.title, modified = note.modified) else it }) }
            note
        }
    }

    /** [save], finished even if the screen that asked goes meanwhile: the version it leaves is what a later save is made from. */
    suspend fun saveThrough(hostId: String, id: String, body: String): Note {
        val done = CompletableDeferred<Result<Note>>()
        later { done.complete(runCatching { save(hostId, id, body) }) }
        return done.await().getOrThrow()
    }

    /** What a note had as it closed: saved now, after a save still out, or once the computer is back. */
    fun leave(hostId: String, id: String, body: String) {
        val key = key(hostId, id)
        if (key in deleted) return
        left[key] = body
        later {
            while (reached(hostId) && left[key] == body && key !in deleted) {
                try {
                    save(hostId, id, body)
                    load(hostId)
                } catch (e: RequestFailed) {
                    if (e.code == "conflict") {
                        left.remove(key, body)
                        notice("That note changed on ${name(hostId)}, so your last changes to it weren't saved.", true)
                    } else if (isConnected(hostId)) {
                        // Kept: opening the note again carries on from these words.
                        notice(e.message ?: "Couldn't save the note.", true)
                        return@later
                    }
                }
            }
        }
    }

    /** Delete a note: the computer keeps it in the notes folder's Deleted. */
    fun delete(hostId: String, id: String) {
        val key = key(hostId, id)
        if (!deleted.add(key)) return
        val gone = _held.value[hostId]?.list?.firstOrNull { it.id == id }
        change(hostId) { h -> h.copy(list = h.list.filterNot { it.id == id }) }
        left.remove(key)
        later {
            try {
                tell(hostId, ClientMessage.DeleteNote(id))
                open.remove(key)
            } catch (e: RequestFailed) {
                deleted.remove(key)
                notice(e.message ?: "Couldn't delete the note.", true)
                if (gone != null) change(hostId) { h ->
                    if (h.list.any { it.id == id }) h else h.copy(list = (h.list + gone).sortedByDescending { it.modified })
                }
            }
        }
    }

    /** Keep a photo with the computer's notes: the line that shows it. */
    suspend fun addImage(hostId: String, id: String, data: String): NoteImage = ask(hostId, AddNoteImage(id, data)).read()
}
