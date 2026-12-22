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
