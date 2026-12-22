package dev.trek.mobile.model

import dev.trek.mobile.proto.ThreadSummary

/**
 * One row of a unified diff, as the iPhone's `DiffText.Line`: a hunk's band, a line added, removed
 * or unchanged with its number, or git's own note ("No newline at end of file").
 */
data class DiffLine(
    /** Its row in the diff: unique within the file, what a comment on it is kept by. */
    val id: Int,
    val kind: Kind,
    val number: Int? = null,
    val text: String,
    /** The characters that differ from the line it replaces, as [start, end). */
    val changed: IntRange? = null,
) {
    enum class Kind { Hunk, Added, Removed, Context, Note }

    /** The row for a screen reader: "Line 42, added: let x = 1". */
    val spoken: String
        get() {
            val what = when (kind) { Kind.Added -> "added"; Kind.Removed -> "removed"; else -> "unchanged" }
            return listOfNotNull(number?.let { "Line $it" }, what).joinToString(", ") + ": " + text
        }
}

object Diff {
    /** Lines longer than this aren't compared: nothing of them would fit on the screen at once. */
    private const val LONGEST_COMPARED = 2000
    /** The most columns of indent drawn: past this, a line would have no room left. */
    const val DEEPEST_INDENT = 24

    /** A unified diff's rows: the file header before the first hunk says nothing the screen doesn't already. */
    fun parse(diff: String): List<DiffLine> {
        val out = mutableListOf<DiffLine>()
        var old = 0
        var new = 0
        var inHunk = false
        val rows = diff.split("\n")
        rows.forEachIndexed { i, s ->
            when {
                s.startsWith("@@") -> {
                    inHunk = true
                    // "@@ -212,9 +212,14 @@ impl Thread {"
                    val parts = s.split(' ').filter { it.isNotEmpty() }
                    if (parts.size > 2) {
                        old = parts[1].drop(1).substringBefore(',').toIntOrNull() ?: 0
                        new = parts[2].drop(1).substringBefore(',').toIntOrNull() ?: 0
                    }
                    out += DiffLine(i, DiffLine.Kind.Hunk, text = s)
                }
                !inHunk -> Unit
                s.startsWith("+") -> out += DiffLine(i, DiffLine.Kind.Added, new++, s.drop(1))
                s.startsWith("-") -> out += DiffLine(i, DiffLine.Kind.Removed, old++, s.drop(1))
                s.startsWith("\\") -> out += DiffLine(i, DiffLine.Kind.Note, text = s.drop(2))
                s.startsWith("diff --git") -> inHunk = false
                !(s.isEmpty() && i == rows.lastIndex) -> {
                    out += DiffLine(i, DiffLine.Kind.Context, new, s.drop(1))
                    old++
                    new++
                }
            }
        }
        return markChanges(out)
    }

    /**
     * What differs between a line and the one that replaces it: what's left once what they start
     * and end with in common is set aside. Null when they share too little for that to say anything.
     */
    fun changedParts(old: String, new: String): Pair<IntRange?, IntRange?>? {
        if (old.length > LONGEST_COMPARED || new.length > LONGEST_COMPARED) return null
        var start = 0
        while (start < old.length && start < new.length && old[start] == new[start]) start++
        var end = 0
        while (end < old.length - start && end < new.length - start && old[old.length - 1 - end] == new[new.length - 1 - end]) end++
        val shared = start + end
        if (shared * 3 < minOf(old.length, new.length) || shared == 0) return null
        val oldEnd = old.length - end
        val newEnd = new.length - end
        return (if (start < oldEnd) start until oldEnd else null) to (if (start < newEnd) start until newEnd else null)
    }

    /** Marks what changed, where a run of removed lines is followed by as many added ones. */
    private fun markChanges(lines: MutableList<DiffLine>): List<DiffLine> {
        var i = 0
        while (i < lines.size) {
            if (lines[i].kind != DiffLine.Kind.Removed) { i++; continue }
            var removed = i
            while (removed < lines.size && lines[removed].kind == DiffLine.Kind.Removed) removed++
            var added = removed
            while (added < lines.size && lines[added].kind == DiffLine.Kind.Added) added++
            if (added - removed == removed - i) {
                for (k in 0 until removed - i) {
                    changedParts(lines[i + k].text, lines[removed + k].text)?.let { (o, n) ->
                        lines[i + k] = lines[i + k].copy(changed = o)
                        lines[removed + k] = lines[removed + k].copy(changed = n)
                    }
                }
            }
            i = added
        }
        return lines
    }

    /** A line's indent, drawn as room rather than spaces: how many characters, and how many columns (a tab is four). */
    fun indent(text: String): Pair<Int, Int> {
        var characters = 0
        var columns = 0
        for (ch in text) {
            when (ch) {
                ' ' -> columns += 1
                '\t' -> columns += 4
                else -> break
            }
            characters++
        }
        return characters to minOf(columns, DEEPEST_INDENT)
    }
}

/** A comment on one line of a diff, as the diff showed it. */
data class DiffComment(
    val path: String,
    /** The diff's row for the line: unique within the file. */
    val row: Int,
    val number: Int?,
    val removed: Boolean,
    val quote: String,
    val text: String,
) {
    val id: String get() = "$path#$row"

    companion object {
        /**
         * Why the comments can't go yet, or null: the agent waits on a question of its own (they'd
         * be taken as its answer). They stay till it's answered.
         */
        fun heldBack(thread: ThreadSummary?): String? {
            if (thread == null || thread.needs_thread != null || thread.needs?.kind != "question") return null
            return "Answer what ${thread.agent.name.ifEmpty { "the agent" }} asked first, then send the comments."
        }

        /** The message to the agent: each comment under where it is and the line it's about. */
        fun message(list: List<DiffComment>): String {
            val out = mutableListOf("Comments on the diff:")
            for (c in list) {
                val place = c.number?.let { "${c.path}:$it" } ?: c.path
                val block = mutableListOf("`$place`${if (c.removed) " (a line it removes)" else ""}")
                val quote = c.quote.trim(' ', '\t')
                if (quote.isNotEmpty()) block += "> " + if (quote.length > 200) quote.take(199) + "…" else quote
                block += c.text.trim()
                out += block.joinToString("\n")
            }
            return out.joinToString("\n\n")
        }
    }
}
