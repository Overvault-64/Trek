package dev.trek.mobile.proto

import kotlin.math.max
import kotlin.math.roundToInt
import kotlinx.serialization.Serializable

/** A thread that matched, with its whole row (it may not be in the list). */
@Serializable
data class SearchResult(
    val thread: ThreadSummary,
    /** For a message match: an excerpt, on one line. */
    val snippet: String? = null,
    /** The matched words in `snippet`, `[start, end)` in characters. */
    val ranges: List<List<Int>>? = null,
)

// Usage

/** Plan usage, as the computer's Usage card shows it. */
@Serializable
data class Usage(
    /** Agents that reported their plan, in the computer's agent order. */
    val providers: List<ProviderUsage> = emptyList(),
    /** An agent was still being asked: ask again shortly for the rest. */
    val loading: Boolean? = null,
    /** The providers were picked by the user (true) or by Trek. */
    val picked: Boolean? = null,
) {
    /** The most used of any limit shown, 0 to 100. */
    val peak: Double get() = providers.flatMap { it.limits }.maxOfOrNull { it.percent } ?: 0.0
}

@Serializable
data class ProviderUsage(
    val agent: AgentRef = AgentRef(),
    val plan: String? = null,
    /** 5-hour, weekly and per-model windows. Empty: the plan has none. */
    val limits: List<UsageLimit> = emptyList(),
    /** Something the plan reports besides its limits. */
    val note: String? = null,
    val error: String? = null,
    /** It said it has no plan limits. */
    val no_limits: Boolean? = null,
    /** Kept from an earlier run, read at this time (ms). */
    val as_of: Long? = null,
    /** With no limits to show: "Today in Trek: 12K tokens". */
    val today: String? = null,
    /** Resets the agent granted and the user hasn't spent. */
    val resets: List<ResetCredit>? = null,
) {
    /** The limit closest to running out. */
    val tightest: UsageLimit? get() = limits.maxByOrNull { it.percent }

    /** "79% left · 5-hour limit", for a line under the agent's name. */
    val summary: String? get() = tightest?.let { "${it.left}% left · ${it.label}" }

    val saysNoLimits: Boolean get() = no_limits ?: (limits.isEmpty() && error == null && note == null)
}

@Serializable
data class UsageLimit(
    /** "5-hour limit", "Weekly limit". */
    val label: String = "",
    /** 0 to 100 used. */
    val percent: Double = 0.0,
    val resets_at: Long? = null,
    /** "5h", "7d". */
    val window: String? = null,
) {
    /** How much is left, in whole percent. */
    val left: Int get() = max(0.0, 100 - percent).roundToInt()
}

@Serializable
data class ResetCredit(
    val id: String,
    val title: String = "",
    val description: String? = null,
    val expires_at: Long? = null,
)

// Basecamp

enum class BasecampRange(val wire: String, val label: String) {
    TODAY("today", "Today"), WEEK("week", "This week"), ALL("all", "All time")
}

/** The Basecamp recap, worded as the computer words it. */
@Serializable
data class Basecamp(
    val range: String = "today",
    val greeting: String = "",
    val title: String = "",
    val updated_at: Long = 0,
    /** What needs the user first, then finished threads not looked at yet. */
    val review: List<ReviewRow> = emptyList(),
    /** Nothing happened in the range: show `invitation`. */
    val empty: Boolean? = null,
    val invitation: String? = null,
    val narrative: List<RecapSpan> = emptyList(),
    val profile: ElevationProfile? = null,
    val tiles: List<StatTile> = emptyList(),
    /** What a computer with `basecamp_v2` sends: totals, turns over time, the range by project and by model. */
    val totals: BasecampTotals? = null,
    val chart: BasecampChart? = null,
    val projects: List<BasecampRow>? = null,
    val models: List<BasecampRow>? = null,
)

@Serializable
data class BasecampTotals(
    val threads: Int = 0,
    val turns: Int = 0,
    val tokens: Long = 0,
    /** "182K". */
    val tokens_label: String = "",
    /** "—" when none of it has a price. */
    val cost: String = "",
    val failed: Int? = null,
    val agent_secs: Int = 0,
    /** "<1m", "42m", "1h 2m". */
    val agent_time: String = "",
)

/** Turns over the range: hours for today, days for the week, days or weeks for all time. */
@Serializable
data class BasecampChart(
    /** What a bar covers: "hour", "day", "week", "4 weeks". */
    val step: String = "",
    val bars: List<BasecampBar> = emptyList(),
    val ticks: List<BasecampTick> = emptyList(),
    val turns: Int = 0,
    /** "18 turns". */
    val total: String = "",
)

@Serializable
data class BasecampBar(
    /** "2 PM–3 PM", "Tue, Oct 7". */
    val label: String = "",
    val turns: Int = 0,
    val tokens: Long? = null,
    /** "2 PM–3 PM · 4 turns · 12K tokens". */
    val line: String = "",
)

@Serializable
data class BasecampTick(val bar: Int = 0, val label: String = "")

/** A row of the tables by project and by model. */
@Serializable
data class BasecampRow(
    val label: String = "",
    val project: ProjectRef? = null,
    val agent: AgentRef? = null,
    val threads: Int = 0,
    val turns: Int = 0,
    val tokens: Long = 0,
    val tokens_label: String = "",
    val cost: String = "",
    val failed: Int? = null,
) {
    val id: String get() = (agent?.key ?: project?.id ?: "") + "\u0000" + label
}

@Serializable
data class ReviewRow(
    val thread_id: String,
    val title: String = "",
    /** needs_you, failed, paused or done. */
    val status: String = "done",
    /** "Approval", "Plan to review", "Paused until 3 PM"; null when done. */
    val label: String? = null,
    val agent: AgentRef = AgentRef(),
    val project: ProjectRef? = null,
    val additions: Int = 0,
    val deletions: Int = 0,
    val updated_at: Long = 0,
    val unseen: Boolean? = null,
    /** Listed under "Needs you", else under "Needs review" (`basecamp_v2`). */
    val needs_you: Boolean? = null,
)

/** A piece of the recap's sentences: `text`, `strong`, `project` (its badge) or `model` (its logo). */
@Serializable
data class RecapSpan(
    val kind: String = "text",
    val text: String = "",
    val project: ProjectRef? = null,
    val agent: AgentRef? = null,
)

/** Activity drawn as a mountain, the summit flagged, the hiker at "now". */
@Serializable
data class ElevationProfile(
    val buckets: List<ProfileBucket> = emptyList(),
    val summit: Int? = null,
    /** The stretch "now" is in, while the range is current. */
    val now: Int? = null,
    /** Where "now" is across the range, 0 to 1. */
    val now_at: Double? = null,
    /** "Peak at 2 PM". */
    val line: String = "",
    /** "18 prompts". */
    val total: String = "",
    val ticks: List<ProfileTick> = emptyList(),
)

@Serializable
data class ProfileBucket(
    /** Height: agent minutes when turns were timed, else prompts. */
    val value: Double = 0.0,
    val label: String = "",
    val line: String = "",
    val prompts: Int? = null,
    val agent_secs: Int? = null,
    val tokens: Long? = null,
)

@Serializable
data class ProfileTick(val at: Double = 0.0, val label: String = "")

/** A stat tile: a quiet label, the figure, a note under it. */
@Serializable
data class StatTile(
    /** best_model, worked_most_on, tokens, agent_time or plan_left. */
    val kind: String = "unknown",
    val label: String = "",
    val figure: String = "",
    val note: String = "",
    val agent: AgentRef? = null,
    val project: ProjectRef? = null,
    /** Tokens used so far through the range, 0 to 1 a stretch. */
    val sparkline: List<Double>? = null,
    /** How much is left, 0 to 100. */
    val percent: Double? = null,
    val resets_at: Long? = null,
)

// Notes

@Serializable
data class NoteSummary(
    val id: String,
    /** The first line with words in it, without markdown; "Untitled". */
    val title: String = "",
    /** The text after the title, on one line. */
    val preview: String = "",
    val modified: Long = 0,
)

/** A note, whole: markdown, with colour and highlights as inline `<span>` and `<mark>`. */
@Serializable
data class Note(
    val id: String,
    val title: String = "",
    val body: String = "",
    /** Passed back when saving: if the note changed since, the computer refuses. */
    val modified: Long = 0,
)
