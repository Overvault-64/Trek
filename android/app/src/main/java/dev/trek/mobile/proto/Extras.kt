package dev.trek.mobile.proto

import kotlinx.serialization.Serializable

/** The computer's Usage card: up to three providers, in its order. */
@Serializable
data class UsageReply(val providers: List<Provider> = emptyList(), val picked: Boolean = false, val loading: Boolean = false)

@Serializable
data class Provider(
    val agent: AgentRef = AgentRef(),
    val plan: String? = null,
    val limits: List<Limit> = emptyList(),
    val note: String? = null,
    val today: String? = null,
    val as_of: Long? = null,
    val no_limits: Boolean = false,
)

/** `percent` is how much is used. */
@Serializable
data class Limit(val label: String = "", val percent: Double = 0.0, val resets_at: Long? = null, val window: String? = null)

@Serializable
data class SearchReply(val query: String = "", val results: List<SearchHit> = emptyList())

/** `ranges`: the matched words in `snippet`, [start, end) in characters. */
@Serializable
data class SearchHit(val thread: ThreadSummary, val snippet: String? = null, val ranges: List<List<Int>> = emptyList())

@Serializable
data class BasecampReply(
    val range: String = "today",
    val greeting: String? = null,
    val title: String? = null,
    val review: List<ReviewRow> = emptyList(),
    val empty: Boolean = false,
    val invitation: String? = null,
    val totals: Totals? = null,
    val chart: Chart? = null,
    val projects: List<UseRow> = emptyList(),
    val models: List<UseRow> = emptyList(),
    val tiles: List<Tile> = emptyList(),
)

@Serializable
data class ReviewRow(
    val thread_id: String,
    val title: String = "",
    val status: String = "",
    val label: String? = null,
    val agent: AgentRef? = null,
    val project: ProjectRef? = null,
    val additions: Int? = null,
    val deletions: Int? = null,
    val updated_at: Long = 0,
    val unseen: Boolean = false,
    val needs_you: Boolean = false,
)

@Serializable
data class Totals(
    val threads: Int = 0,
    val turns: Int = 0,
    val tokens_label: String = "",
    val cost: String = "",
    val failed: Int = 0,
    val agent_time: String = "",
)

@Serializable
data class Chart(val step: String = "hour", val bars: List<Bar> = emptyList(), val ticks: List<Tick> = emptyList(), val total: String = "")

@Serializable
data class Bar(val label: String = "", val turns: Int = 0, val line: String = "")

@Serializable
data class Tick(val bar: Int = 0, val label: String = "")

/** A row of the by-project or by-model table. */
@Serializable
data class UseRow(
    val label: String = "",
    val project: ProjectRef? = null,
    val agent: AgentRef? = null,
    val threads: Int = 0,
    val turns: Int = 0,
    val tokens_label: String = "",
    val cost: String = "",
    val failed: Int = 0,
)

/** Basecamp's tiles, from a computer without `basecamp_v2`. */
@Serializable
data class Tile(val kind: String = "", val label: String = "", val figure: String = "", val note: String? = null, val agent: AgentRef? = null)

@Serializable
data class NotesReply(val notes: List<NoteSummary> = emptyList())

@Serializable
data class NoteSummary(val id: String, val title: String = "", val preview: String = "", val modified: Long = 0)

@Serializable
data class NoteReply(val note: Note)

@Serializable
data class Note(val id: String, val title: String = "", val body: String = "", val modified: Long = 0)

/**
 * The reply to `sub_agent` and `sub_agent_action`: what one of the agent's own sub-agents (Claude
 * Code's Task, Codex's agents) has done. What a computer leaves out reads as nothing; an item that
 * doesn't decode is left out.
 */
@Serializable
data class SubAgentView(
    val thread_id: String = "",
    val call_id: String = "",
    val link: SubAgentLink = SubAgentLink(),
    /** What it was told to do, when its agent said. */
    val prompt: String? = null,
    /** What it said and called, oldest first (ids `s0`, `s1`… stay put while it works). */
    val items: List<kotlinx.serialization.json.JsonElement> = emptyList(),
    /** Earlier ones the computer let go. */
    val earlier: Int = 0,
    /** Its answer, once it's done. */
    val answer: String? = null,
    val can_stop: Boolean = false,
    val can_message: Boolean = false,
    /** Why there's no message to send it, in the computer's words. */
    val no_message: String? = null,
    /** Its parent's thread waits on the user (maybe for this one): answered there. */
    val asking: Boolean = false,
    /** The computer no longer has its steps (its session ended, or Trek restarted). */
    val gone: Boolean = false,
) {
    val steps: List<Item> by lazy { items.mapNotNull { runCatching { wireJson.decodeFromJsonElement(Item.serializer(), it) }.getOrNull() } }

    /** Still at work, and the computer still has it: worth asking again. */
    val keepsChanging: Boolean get() = (link.state == "running" || link.state == "needs_you") && !gone
}

/** The reply to `turn_preview`: what confirming an undo, retry or rewind would take back. */
@Serializable
data class TurnPreview(
    val thread_id: String? = null,
    val item_id: String? = null,
    /** The agent can't take its own session back: it carries on in a new one, with a recap. */
    val recap: Boolean = false,
    /** What "Also restore files" would do, file by file; null when there's no checkpoint (`unavailable` says why). */
    val files: List<PreviewFile>? = null,
    val unavailable: String? = null,
)

@Serializable
data class PreviewFile(val path: String = "", val change: String = "") {
    /** What restoring does to it, as the computer's confirmation says it. */
    val verb: String
        get() = when (change) {
            "revert" -> "revert"
            "delete" -> "delete"
            "bring_back" -> "bring back"
            "kept" -> "left as is (newer)"
            else -> "left as is"
        }
}

/** The reply to `background_output`: the end of a task's output, or none when it can't be read yet. */
@Serializable
data class BackgroundOutput(val thread_id: String? = null, val task_id: String? = null, val output: String? = null)
