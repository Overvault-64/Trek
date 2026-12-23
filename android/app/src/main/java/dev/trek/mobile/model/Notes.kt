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
import java.util.concurrent.atomic.AtomicLong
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
    /** Waits until the computer is out of reach. */
    private val lost: suspend (hostId: String) -> Unit,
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

    /** Notes deleted here, and which asking for the list came after the computer had: an earlier one may still hold them. */
    private val deleted = ConcurrentHashMap<String, Long>()
    private val asks = AtomicLong()

    private val _photos = MutableStateFlow<Map<String, String?>>(emptyMap())
    /** Photos on their way into a note, by "host/note": null until the computer has it, then the line that shows it. */
    val photos: StateFlow<Map<String, String?>> = _photos

    /** Notes made here: left empty, they go again. */
    private val made: MutableSet<String> = ConcurrentHashMap.newKeySet()

    fun key(hostId: String, id: String) = "$hostId/$id"
    private fun change(hostId: String, with: (HeldNotes) -> HeldNotes) = _held.update { it + (hostId to with(it[hostId] ?: HeldNotes())) }

    fun load(hostId: String) {
        change(hostId) { it.copy(loading = true) }
        val asked = asks.incrementAndGet()
        later {
            try {
                val list = ask(hostId, ClientMessage.Notes).read<NotesReply>().notes.sortedByDescending { it.modified }
                    .filter { n -> (deleted[key(hostId, n.id)] ?: 0) <= asked }
                // Brought back on the computer since: a note like any other.
                list.forEach { deleted.remove(key(hostId, it.id)) }
                change(hostId) { it.copy(list = list, loaded = true, loading = false, failed = false) }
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

    /** What the note had unsaved as it closed, for the screen that shows it again: its to save now. */
    fun takeLeft(hostId: String, id: String): String? = left.remove(key(hostId, id))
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
            val note = try {
                ask(hostId, ClientMessage.SaveNote(id, body, open[key]?.modified)).read<NoteReply>().note
            } catch (e: RequestFailed) {
                // A save that went through though its answer was lost: the change is this one.
                if (e.code != "conflict") throw e
                read(hostId, id).takeIf { it.body == body } ?: throw e
            }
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
        if (deleted.containsKey(key)) return
        left[key] = body
        later {
            while (reached(hostId) && left[key] == body && !deleted.containsKey(key)) {
                try {
                    save(hostId, id, body)
                    load(hostId)
                } catch (e: RequestFailed) {
                    if (e.code == "conflict") {
                        left.remove(key, body)
                        notice("That note changed on ${name(hostId)}, so your last changes to it weren't saved.", true)
                    } else if (isConnected(hostId)) {
                        // Kept, and tried again once the computer has gone and come back.
                        notice(e.message ?: "Couldn't save the note.", true)
                        lost(hostId)
                    }
                }
            }
        }
    }

    /** Delete a note: the computer keeps it in the notes folder's Deleted. */
    fun delete(hostId: String, id: String) {
        val key = key(hostId, id)
        if (deleted.putIfAbsent(key, Long.MAX_VALUE) != null) return
        val gone = _held.value[hostId]?.list?.firstOrNull { it.id == id }
        change(hostId) { h -> h.copy(list = h.list.filterNot { it.id == id }) }
        left.remove(key)
        later {
            try {
                tell(hostId, ClientMessage.DeleteNote(id))
                open.remove(key)
                deleted[key] = asks.get() + 1
            } catch (e: RequestFailed) {
                deleted.remove(key)
                notice(e.message ?: "Couldn't delete the note.", true)
                if (gone != null) change(hostId) { h ->
                    if (h.list.any { it.id == id }) h else h.copy(list = (h.list + gone).sortedByDescending { it.modified })
                }
            }
        }
    }

    /**
     * Keeps a photo with the computer's notes ([read]: the photo as it goes there, null when it can't
     * be read). The app's work, not the screen's: turning the phone meanwhile loses nothing.
     */
    fun addPhoto(hostId: String, id: String, read: suspend () -> String?) {
        val key = key(hostId, id)
        _photos.update { it + (key to null) }
        later {
            var line: String? = null
            try {
                val data = read()
                if (data == null) notice("That photo couldn't be read", true) else line = ask(hostId, AddNoteImage(id, data)).read<NoteImage>().markdown
            } catch (e: RequestFailed) {
                notice(e.message ?: "Couldn't add that photo.", true)
            } finally {
                _photos.update { if (line == null) it - key else it + (key to line) }
            }
        }
    }

    /** The photo's line is in the note. */
    fun photoPlaced(hostId: String, id: String) = _photos.update { it - key(hostId, id) }
}
