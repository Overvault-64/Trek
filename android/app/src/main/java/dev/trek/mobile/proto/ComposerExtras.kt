package dev.trek.mobile.proto

import kotlinx.serialization.Serializable
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

// What the composer reaches besides a message (crates/trek-remote/src/protocol.rs, `commands`;
// protocol/side_chat.rs; protocol/composer_bars.rs, `switch_preview`): the `/` picker's commands,
// the side chat beside a thread, and a move to another agent that waits for the next message.

/** A slash command, as the computer's `/` picker lists it. */
@Serializable
data class CommandInfo(
    /** Without the slash: "permissions full", "compact". */
    val name: String = "",
    val description: String = "",
    /** command · skill · agent. */
    val kind: String = "command",
    /** One of Trek's own: the computer answers it, not the agent. */
    val trek: Boolean = false,
)

/** The reply to `commands`. */
@Serializable
data class CommandsReply(val thread_id: String = "", val commands: List<CommandInfo> = emptyList())

/** The reply to `side_chat`: the side chat's row (found, or just started); none yet without it. */
@Serializable
data class SideChatReply(val thread_id: String = "", val side: ThreadSummary? = null)

/** The move to another agent a thread's next message makes, as the computer's bar says it. */
@Serializable
data class PendingSwitch(
    val agent: AgentRef = AgentRef(),
    val model: String? = null,
    val model_label: String? = null,
    val effort: String? = null,
    /** Where it goes: "Codex", "Codex · Work", "the Work account". */
    val to: String = "",
    /** What it's on now, for "Stay on …". */
    val from: String = "",
)

/** The reply to `switch_preview`: what the next message carries to the new agent. */
@Serializable
data class SwitchPreview(
    val thread_id: String? = null,
    val text: String = "",
    val tokens: Long = 0,
    val budget: Long = 0,
    val left_out: String? = null,
)

/** The slash commands a thread offers (answered with `commands`). */
data class ListCommands(val threadId: String) : ClientMessage {
    override fun encode(id: String?) = obj("commands", id) { put("thread_id", threadId) }
}

/**
 * The side chat beside a thread (feature `side_chat`): without [text] the newest one it has, with
 * it a new one started with that as its first message. Answered with `side_chat`.
 */
data class OpenSideChat(val threadId: String, val text: String? = null) : ClientMessage {
    override fun encode(id: String?) = obj("side_chat", id) {
        put("thread_id", threadId)
        text?.let { put("text", it) }
    }
}

/** What the move waiting for the next message carries (feature `switch_preview`). */
data class AskSwitchPreview(val threadId: String) : ClientMessage {
    override fun encode(id: String?) = obj("switch_preview", id) { put("thread_id", threadId) }
}

/** "Stay on …": the move waiting for the next message is dropped (`thread_action` `stay_on_agent`). */
data class StayOnAgent(val threadId: String) : ClientMessage {
    override fun encode(id: String?) = obj("thread_action", id) {
        put("thread_id", threadId)
        put("action", buildJsonObject { put("kind", "stay_on_agent") })
    }
}
