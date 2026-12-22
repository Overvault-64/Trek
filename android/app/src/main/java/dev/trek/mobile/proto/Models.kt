package dev.trek.mobile.proto

import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonObject

// The shapes of protocol v1 (docs/MOBILE.md, "Wire protocol"). Enumerations stay strings, so a value
// this app doesn't know reads as "other" where it's shown rather than failing the message.

@Serializable
data class HostInfo(val id: String, val name: String, val version: String? = null)

@Serializable
data class ProjectRef(
    val id: String = "",
    val name: String = "No project",
    val hue: Int = 212,
    val monogram: String = "",
) {
    /** No project: the computer's "none" (an empty id, or one ending in ":"). Shows nothing. */
    val isNone: Boolean get() = id.isEmpty() || id.endsWith(":")
}

@Serializable
data class AgentRef(val key: String = "", val name: String = "", val logo: String? = null)

@Serializable
data class Needs(val kind: String = "approval", val text: String = "")

@Serializable
data class SubAgent(
    val agent: AgentRef? = null,
    val model: String? = null,
    val title: String = "",
    val state: String = "running",
    val since: Long? = null,
    val thread_id: String? = null,
)

@Serializable
data class ThreadSummary(
    val id: String,
    val title: String = "",
    val project: ProjectRef? = null,
    val agent: AgentRef = AgentRef(),
    val model: String? = null,
    val model_label: String? = null,
    val run_state: String = "idle",
    val needs: Needs? = null,
    val needs_thread: String? = null,
    val section: String = "inbox",
    val unseen: Boolean = false,
    val pinned: Boolean = false,
    val branch: String? = null,
    val worktree: Boolean = false,
    val activity: String? = null,
    val step: String? = null,
    val working_since: Long? = null,
    val updated_at: Long = 0,
    val additions: Int? = null,
    val deletions: Int? = null,
    val snoozed_until: Long? = null,
    val sub_agents: List<SubAgent>? = null,
    val busy_in_background: Boolean? = null,
    val background: List<String>? = null,
    val parent_id: String? = null,
    val effort: String? = null,
    val effort_label: String? = null,
    /** Follow-ups held for after the running turn, in order (feature `queue_action`). */
    val queued: List<Queued> = emptyList(),
) {
    val runState: RunState get() = RunState.of(run_state)
    val sectionKind: Section get() = Section.of(section)

    /** It waits on the user: an approval, a question, a plan, a limit, or it failed. */
    val waitsOnYou: Boolean get() = needs != null || runState == RunState.NEEDS_YOU || runState == RunState.FAILED

    private val runningSubAgents: List<SubAgent>
        get() = sub_agents.orEmpty().filter { it.state == "running" || it.state == "needs_you" }

    /** Its turn is over but it still waits on what it started (the Mac's "Waiting"). */
    val waitsInBackground: Boolean
        get() = busy_in_background ?: (runState == RunState.IDLE && needs == null && runningSubAgents.isNotEmpty())

    /** Working, or waiting on what it started: the Mac counts both as at work. */
    val atWork: Boolean get() = runState == RunState.WORKING || waitsInBackground
}

enum class RunState {
    IDLE, WORKING, NEEDS_YOU, FAILED;

    companion object {
        fun of(s: String) = when (s) {
            "working" -> WORKING
            "needs-you" -> NEEDS_YOU
            "failed" -> FAILED
            else -> IDLE
        }
    }
}

enum class Section {
    PINNED, INBOX, WORKING, SNOOZED, SETTLED;

    companion object {
        fun of(s: String) = when (s) {
            "pinned" -> PINNED
            "working" -> WORKING
            "snoozed" -> SNOOZED
            "settled" -> SETTLED
            else -> INBOX
        }
    }
}

/** A follow-up the computer holds for after the running turn. */
@Serializable
data class Queued(val text: String = "", val images: Int = 0, val from: String? = null, val reset: Boolean = false)

@Serializable
data class ProjectSummary(
    val id: String,
    val name: String = "",
    val hue: Int = 212,
    val monogram: String = "",
    val branch: String? = null,
    val is_repo: Boolean = false,
)

@Serializable
data class ModelOption(val id: String, val label: String = "")

@Serializable
data class AgentOption(
    val key: String,
    val name: String = "",
    val default_model: String? = null,
    val models: List<ModelOption> = emptyList(),
    val logo: String? = null,
)

@Serializable
data class QuestionOption(val label: String, val description: String? = null)

@Serializable
data class Question(
    val header: String? = null,
    val question: String = "",
    val options: List<QuestionOption> = emptyList(),
    val multi: Boolean = false,
    val secret: Boolean = false,
)

@Serializable
data class QA(val question: String = "", val answer: String = "")

@Serializable
data class ChangedFile(
    val path: String = "",
    val status: String = "modified",
    val from: String? = null,
    val added: Int = 0,
    val removed: Int = 0,
    val binary: Boolean = false,
)

/**
 * One transcript item. Kinds share one flat shape (each kind uses its own fields), so an item of a
 * kind this app doesn't draw still decodes and shows as "Update Trek on this phone to see this".
 */
@Serializable
data class Item(
    val id: String,
    val seq: Long = 0,
    val at: Long? = null,
    val kind: String,
    val text: String? = null,
    val images: Int? = null,
    val streaming: Boolean? = null,
    // tool
    val call_id: String? = null,
    val tool: String? = null,
    val title: String? = null,
    val detail: String? = null,
    val status: String? = null,
    val output: String? = null,
    val added: Int? = null,
    val removed: Int? = null,
    // requests
    val request_id: String? = null,
    val state: String? = null,
    val questions: List<Question>? = null,
    val answers: List<QA>? = null,
    val markdown: String? = null,
    val session_label: String? = null,
    /** An approval asked about every time: by a rule of the user's ("…"), or by Trek itself. */
    val asked_by: String? = null,
    val asked_by_trek: Boolean? = null,
    // turn_end, limit, handoff
    val took_secs: Int? = null,
    val resets_at: Long? = null,
    val from: String? = null,
    val to: String? = null,
    // thread_link
    val link: String? = null,
    val thread_id: String? = null,
    // changes
    val files: List<ChangedFile>? = null,
    // card
    val card: JsonObject? = null,
) {
    val isPendingRequest: Boolean
        get() = (kind == "approval" || kind == "question" || kind == "plan") && state == "pending"
}

/** What the Mac knows how to answer: approval, questions or plan. */
sealed interface AnswerResponse {
    /** `decision`: allow · allow_for_session · deny. `read`: the whole request was there to read. */
    data class Approval(val decision: String, val read: Boolean) : AnswerResponse
    data class Questions(val answers: List<QA>) : AnswerResponse
    data class Plan(val approve: Boolean, val feedback: String?) : AnswerResponse
}
