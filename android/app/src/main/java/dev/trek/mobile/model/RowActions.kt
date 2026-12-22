package dev.trek.mobile.model

import dev.trek.mobile.proto.Item
import dev.trek.mobile.proto.ModelOption
import dev.trek.mobile.proto.Queued

/** An action under a message or a turn, as the iPhone's `RowAction`. */
sealed interface RowAction {
    data class Copy(val text: String) : RowAction
    data class CopyResponse(val end: String) : RowAction
    data class Undo(val end: String) : RowAction
    data class Retry(val end: String, val model: ModelOption?) : RowAction
    data class Fork(val item: String) : RowAction
    data class Rewind(val user: String, val edit: Boolean) : RowAction
}

/** An undo, retry or rewind waiting for the user to confirm it: what the confirmation says. */
data class Confirmation(val action: String, val item: String, val model: ModelOption? = null, val edit: Boolean = false) {
    val title: String
        get() = when (action) {
            "undo" -> "Undo this turn?"
            "retry" -> model?.let { "Retry with ${it.label.ifEmpty { it.id }}?" } ?: "Retry this turn?"
            "rewind" -> if (edit) "Edit this message?" else "Rewind to this message?"
            else -> "Fork from here?"
        }

    val message: String
        get() = when (action) {
            "undo" -> "Your message and everything after it go; the message waits in the composer."
            "retry" -> "The answer goes, and your message is sent again."
            "rewind" -> if (edit) "Back to before this message, to change it and send it again." else "Back to before this message; it waits in the composer."
            else -> ""
        }

    val verb: String
        get() = when (action) {
            "undo" -> "Undo"
            "retry" -> "Retry"
            "rewind" -> if (edit) "Edit" else "Rewind"
            else -> "Fork"
        }
}

object TurnRows {
    /** What Trek tells the agent when its sub-agents or the threads it started report back. */
    const val WAKE_PREFIX = "[Trek] "

    fun isWake(text: String?): Boolean = text?.startsWith(WAKE_PREFIX) == true

    /** A message the user wrote (not Trek waking the agent): the latest one has its actions out. */
    fun isPrompt(b: Block): Boolean = b is Block.One && b.item.kind == "user" && !isWake(b.item.text)

    /**
     * The blocks that end a turn, as the computer sees them: its `turn_end`, else (a turn that
     * failed, hit a limit or was interrupted) the error, limit or notice it stopped with. `open`:
     * the last turn is still running, so it hasn't ended.
     */
    fun ends(blocks: List<Block>, open: Boolean): List<String> {
        val ends = mutableListOf<String>()
        var ended = false
        var worked = false
        var stop: String? = null
        fun close() {
            if (!ended) stop?.let { ends.add(it) }
            ended = false; worked = false; stop = null
        }
        for (b in blocks) {
            when (b) {
                is Block.Steps -> { worked = true; stop = null }
                is Block.One -> when (b.item.kind) {
                    "user" -> if (b.item.aside != true) close()
                    "turn_end" -> { ends.add(b.id); ended = true }
                    "assistant", "approval", "question", "plan" -> { worked = true; stop = null }
                    "tool" -> if (b.item.sub_agent != null) { worked = true; stop = null }
                    "error", "limit" -> stop = b.id
                    "notice" -> if (worked) stop = b.id
                    else -> Unit
                }
            }
        }
        if (!open) close()
        return ends
    }

    /** The answer a turn gave, its parts joined, for "Copy response". */
    fun responseText(items: List<Item>, endId: String): String {
        val end = items.indexOfFirst { it.id == endId }
        if (end < 0) return ""
        val parts = mutableListOf<String>()
        for (i in end - 1 downTo 0) {
            val it = items[i]
            if (it.kind == "user") break
            if (it.kind == "assistant") it.text?.let(parts::add)
        }
        return parts.reversed().joinToString("\n\n")
    }

    /** The models a turn can be retried with: the thread's agent's others. */
    fun retryModels(models: List<ModelOption>, current: String?, default: String? = null): List<ModelOption> {
        val now = if (current != null) models.firstOrNull { same(current, it.id) }?.id ?: current
            else models.firstOrNull { it.id == "claude-opus-5-5" }?.id ?: models.firstOrNull { it.id == default }?.id ?: models.firstOrNull()?.id
        return models.filter { m -> now == null || !same(now, m.id) }
    }

    /** True when `id` is `candidate` or a dated snapshot of it (`claude-haiku-4-5-20251001`). */
    fun same(id: String, candidate: String): Boolean {
        if (id == candidate) return true
        if (!id.startsWith("$candidate-")) return false
        val date = id.substring(candidate.length + 1)
        return date.length == 8 && date.all { it.isDigit() }
    }

    /** When it was sent or finished, as a message's footer says it: "10:42 AM" today, "Mon 10:42 AM" this week, else "Oct 3, 10:42 AM". */
    fun clock(ms: Long, now: Long = System.currentTimeMillis(), zone: java.time.ZoneId = java.time.ZoneId.systemDefault(), locale: java.util.Locale = java.util.Locale.getDefault()): String {
        val at = java.time.Instant.ofEpochMilli(ms).atZone(zone)
        val today = java.time.Instant.ofEpochMilli(now).atZone(zone)
        val time = java.time.format.DateTimeFormatter.ofLocalizedTime(java.time.format.FormatStyle.SHORT).withLocale(locale).format(at)
        return when {
            at.toLocalDate() == today.toLocalDate() -> time
            now - ms < 6 * 86_400_000L -> java.time.format.DateTimeFormatter.ofPattern("EEE", locale).format(at) + " " + time
            else -> java.time.format.DateTimeFormatter.ofPattern("MMM d", locale).format(at) + ", " + time
        }
    }
}

object QueueRows {
    /** Each message with its place among those waiting for the same thing (after the turn, or the reset). */
    fun places(queued: List<Queued>): List<Pair<Int, Queued>> {
        var turn = 0
        var reset = 0
        return queued.map { q -> if (q.reset) (reset++ to q) else (turn++ to q) }
    }

    /** When it goes, or whose it is when another thread's agent sent it. */
    fun caption(q: Queued): String {
        val whenGoes = if (q.reset) "Sends when your limit resets" else "Sends after this turn"
        val from = q.from ?: return whenGoes
        return if (q.reset) "From $from · $whenGoes" else "From $from"
    }

    /** Its first line, or its images when it has no words. */
    fun preview(text: String, images: Int): String {
        val first = text.lineSequence().firstOrNull { it.isNotEmpty() }.orEmpty()
        if (first.isNotEmpty()) return first
        return "$images image${if (images == 1) "" else "s"}"
    }
}

/** The background card's words. */
object BackgroundWords {
    /** A command's first line, its runs of spaces closed up. */
    fun oneLine(title: String): String {
        val first = title.lineSequence().firstOrNull { it.isNotEmpty() } ?: title
        return first.split(' ').filter { it.isNotEmpty() }.joinToString(" ")
    }
}
