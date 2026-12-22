package dev.trek.mobile.proto

import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.decodeFromJsonElement
import kotlinx.serialization.json.put

// What the thread list, Search, Usage, Basecamp and Notes ask a computer for (docs/MOBILE.md).

/** What a computer serves beyond the first protocol, as `welcome` lists it (`features`). */
object Feature {
    const val SEARCH = "search"
    const val SUB_AGENTS = "sub_agents"
    const val SNOOZE = "snooze"
    const val MARK_UNREAD = "mark_unread"
    const val DELETE = "delete"
    const val REGENERATE_TITLE = "regenerate_title"
    const val USE_RESET = "use_reset"
    const val BASECAMP_V2 = "basecamp_v2"
    const val NOTE_IMAGES = "note_images"
    const val NOTE_FILES = "note_files"
    const val MACHINES = "machines"
    const val SIDE_CHAT = "side_chat"
}

/** The computer's snooze menu. */
enum class SnoozePreset(val wire: String, val label: String) {
    HOUR("hour", "For 1 hour"),
    THREE_HOURS("three_hours", "For 3 hours"),
    TOMORROW("tomorrow", "Until tomorrow morning"),
    NEXT_WEEK("next_week", "Until next week"),
}

/** What the sidebar's thread menu does (`thread_action`). */
sealed interface ThreadAction {
    val kind: String
    fun JsonObjectBuilder.fill() {}
    fun json(): JsonObject = buildJsonObject { put("kind", kind); fill() }

    private data class Plain(override val kind: String) : ThreadAction
    data class Rename(val title: String) : ThreadAction {
        override val kind get() = "rename"
        override fun JsonObjectBuilder.fill() { put("title", title) }
    }

    /** Until `until` (ms), or one of the computer's presets. */
    data class Snooze(val until: Long? = null, val preset: SnoozePreset? = null) : ThreadAction {
        override val kind get() = "snooze"
        override fun JsonObjectBuilder.fill() {
            until?.let { put("until", it) }
            preset?.let { put("preset", it.wire) }
        }
    }

    /** Unconfirmed, the computer answers `conflict` with what its confirmation says. */
    data class Delete(val confirmed: Boolean) : ThreadAction {
        override val kind get() = "delete"
        override fun JsonObjectBuilder.fill() { if (confirmed) put("confirmed", true) }
    }

    companion object {
        val Pin: ThreadAction = Plain("pin")
        val Unpin: ThreadAction = Plain("unpin")
        val Settle: ThreadAction = Plain("settle")
        val Unsettle: ThreadAction = Plain("unsettle")
        val Archive: ThreadAction = Plain("archive")
        val Wake: ThreadAction = Plain("wake")
        val MarkUnread: ThreadAction = Plain("mark_unread")
        val RegenerateTitle: ThreadAction = Plain("regenerate_title")
    }
}

/** The requests of these screens. */
sealed interface HomeMessage : ClientMessage {
    data class Act(val threadId: String, val action: ThreadAction) : HomeMessage {
        override fun encode(id: String?) = obj("thread_action", id) {
            put("thread_id", threadId)
            put("action", action.json())
        }
    }

    data object MachineInfo : HomeMessage {
        override fun encode(id: String?) = obj("machine_info", id) {}
    }

    data class Search(val query: String, val limit: Int? = null) : HomeMessage {
        override fun encode(id: String?) = obj("search", id) {
            put("query", query)
            limit?.let { put("limit", it) }
        }
    }

    data object Usage : HomeMessage {
        override fun encode(id: String?) = obj("usage", id) {}
    }

    /** Spend one of the resets an agent granted. */
    data class UseReset(val creditId: String) : HomeMessage {
        override fun encode(id: String?) = obj("use_reset", id) { put("credit_id", creditId) }
    }

    data class Basecamp(val range: BasecampRange) : HomeMessage {
        override fun encode(id: String?) = obj("basecamp", id) { put("range", range.wire) }
    }

    data object Notes : HomeMessage {
        override fun encode(id: String?) = obj("notes", id) {}
    }

    data class ReadNote(val noteId: String) : HomeMessage {
        override fun encode(id: String?) = obj("note", id) { put("note_id", noteId) }
    }

    data class CreateNote(val body: String) : HomeMessage {
        override fun encode(id: String?) = obj("create_note", id) { put("body", body) }
    }

    /** `modified`: as it was read; the computer refuses (`conflict`) if the note changed since. */
    data class SaveNote(val noteId: String, val body: String, val modified: Long?) : HomeMessage {
        override fun encode(id: String?) = obj("save_note", id) {
            put("note_id", noteId)
            put("body", body)
            modified?.let { put("modified", it) }
        }
    }

    data class DeleteNote(val noteId: String) : HomeMessage {
        override fun encode(id: String?) = obj("delete_note", id) { put("note_id", noteId) }
    }
}

/** Their replies. */
sealed interface HomeReply : ServerMessage {
    data class MachineInfo(override val re: String?, val platform: String) : HomeReply
    data class SearchResults(override val re: String?, val results: List<SearchResult>) : HomeReply
    data class UsageReply(override val re: String?, val usage: Usage) : HomeReply
    data class BasecampReply(override val re: String?, val basecamp: Basecamp) : HomeReply
    data class Notes(override val re: String?, val notes: List<NoteSummary>) : HomeReply
    data class NoteReply(override val re: String?, val note: Note) : HomeReply
}

/** Reads one of these replies; null when `type` isn't one of them. */
internal fun decodeHome(type: String, re: String?, o: JsonObject): ServerMessage? = when (type) {
    "machine_info" -> HomeReply.MachineInfo(re, o.str("platform").orEmpty())
    "search_results" -> HomeReply.SearchResults(re, o.each("results"))
    // An entry that doesn't read is left out, not the whole reply.
    "usage" -> HomeReply.UsageReply(re, wireJson.decodeFromJsonElement<Usage>(JsonObject(o - "providers")).copy(providers = o.each("providers")))
    "basecamp" -> HomeReply.BasecampReply(
        re, wireJson.decodeFromJsonElement<Basecamp>(JsonObject(o - "review")).copy(review = o.each("review")),
    )
    "notes" -> HomeReply.Notes(re, o.each("notes"))
    "note" -> HomeReply.NoteReply(re, o.decode<Note>("note")!!)
    else -> null
}
