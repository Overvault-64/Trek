package dev.trek.mobile.phone

import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.Note
import dev.trek.mobile.proto.NoteReply
import dev.trek.mobile.proto.NoteSummary
import dev.trek.mobile.proto.NotesReply
import dev.trek.mobile.proto.ServerMessage
import dev.trek.mobile.proto.wireJson
import java.util.UUID
import kotlinx.serialization.json.encodeToJsonElement
import kotlinx.serialization.json.jsonObject

/** The notes kept on this phone. */
internal class PhoneNotes(private val store: PhoneStore, private val now: () -> Long) {
    private var all = store.loadNotes()

    fun list(): ServerMessage = reply("notes", NotesReply(all.sortedByDescending { it.modified }.map(::summary)))

    fun note(id: String): ServerMessage = reply("note", NoteReply(find(id)))

    fun create(body: String): ServerMessage = Note("n-${shortId()}", title(body), body, now()).let {
        keep(all + it)
        reply("note", NoteReply(it))
    }

    fun save(id: String, body: String, modified: Long?): ServerMessage {
        val old = find(id)
        if (modified != null && modified != old.modified) {
            throw RequestFailed("This note changed since you opened it. Open it again to see the change.", "conflict")
        }
        // Later than the copy it replaces, whatever the clock says: that's how a change is told.
        val saved = Note(id, title(body), body, maxOf(now(), old.modified + 1))
        keep(all.map { if (it.id == id) saved else it })
        return reply("note", NoteReply(saved))
    }

    fun delete(id: String) = keep(all.filter { it.id != id })

    private fun find(id: String) = all.firstOrNull { it.id == id } ?: throw RequestFailed("That note isn't on this ${ThisDevice.NOUN} any more.", "not_found")

    private fun keep(notes: List<Note>) {
        if (!store.saveNotes(notes)) throw RequestFailed("This ${ThisDevice.NOUN} couldn't save the note. Is its storage full?", "host_error")
        all = notes
    }

    private inline fun <reified T> reply(type: String, value: T) = ServerMessage.Reply(type, null, wireJson.encodeToJsonElement(value).jsonObject)

    companion object {
        /** A note's title: its first line that says something, without its marks. */
        fun title(body: String): String =
            body.lineSequence().map { it.trim { c -> c in "#-*[] x" || c.isWhitespace() } }.firstOrNull { it.isNotEmpty() }?.take(80) ?: "Untitled"

        fun summary(n: Note): NoteSummary =
            NoteSummary(n.id, n.title, n.body.lineSequence().map(::plain).filter { it.isNotEmpty() }.drop(1).take(3).joinToString(" "), n.modified)

        private val LEAD = Regex("""^\s*(#+\s*|>\s?|[-*+]\s+\[[ xX]]\s+|[-*+]\s+|\d+\.\s+)""")
        private val TAG = Regex("<[^>]*>")
        private val LINK = Regex("""!?\[([^]]*)]\([^)]*\)""")
        private val MARKS = Regex("[*_~`]")

        /** A line without its markdown, as the computer's list shows it. */
        fun plain(line: String): String =
            line.replaceFirst(LEAD, "").replace(TAG, "").replace(LINK) { it.groupValues[1] }.replace(MARKS, "").trim()
    }
}

internal fun shortId(): String = UUID.randomUUID().toString().take(8)
