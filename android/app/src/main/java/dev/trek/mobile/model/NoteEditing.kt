package dev.trek.mobile.model

import kotlin.math.max
import kotlin.math.min

/**
 * The computer's note formatting, done to markdown text and a selection: wrap the selection in
 * markers, turn lines into a list or a heading, carry a list on at a new line. Offsets are the
 * text's own. Whatever the phone can't edit stays in the text as it is.
 */
object NoteEditing {
    /** The text after an edit, and what's selected in it: from [start] to [end]. */
    data class Edit(val text: String, val start: Int, val end: Int = start)

    sealed interface Block {
        val prefix: String

        data class Heading(val level: Int) : Block { override val prefix get() = "#".repeat(level) + " " }
        data object Bullets : Block { override val prefix = "- " }
        data object Numbers : Block { override val prefix = "1. " }
        data object Checklist : Block { override val prefix = "- [ ] " }
        data object Quote : Block { override val prefix = "> " }
    }

    /** A colour a note can use: its name, the text colour and the highlight. */
    data class Ink(val name: String, val text: String, val mark: String)

    val colors = listOf(
        Ink("Red", "#ef4444", "#ef444440"), Ink("Orange", "#f97316", "#f9731640"), Ink("Yellow", "#eab308", "#facc1550"),
        Ink("Green", "#22c55e", "#22c55e40"), Ink("Teal", "#14b8a6", "#14b8a640"), Ink("Blue", "#3b82f6", "#3b82f640"),
        Ink("Purple", "#a855f7", "#a855f740"), Ink("Pink", "#ec4899", "#ec489940"),
    )

    /**
     * Wrap the selection in [open] and [close], or take them off when it already has them. With
     * nothing selected, the cursor lands between the two.
     */
    fun wrap(text: String, lo: Int, hi: Int, open: String, close: String): Edit {
        val (o, c) = open.length to close.length
        // Already wrapped just outside the selection: unwrap.
        if (lo >= o && text.startsWith(open, lo - o) && text.startsWith(close, hi)) {
            return Edit(text.removeRange(hi, hi + c).removeRange(lo - o, lo), lo - o, hi - o)
        }
        // The selection itself carries them: unwrap.
        if (hi - lo >= o + c && text.startsWith(open, lo) && text.startsWith(close, hi - c)) {
            return Edit(text.removeRange(hi - c, hi).removeRange(lo, lo + o), lo, hi - o - c)
        }
        return Edit(text.substring(0, lo) + open + text.substring(lo, hi) + close + text.substring(hi), lo + o, hi + o)
    }

    /**
     * Put [block] (whole lines: a picture's) in place of the selection, on lines of its own: the
     * text around it keeps its lines, and the cursor goes to the start of the line after it.
     */
    fun insertLines(text: String, lo: Int, hi: Int, block: String): Edit {
        val from = min(lo, text.length)
        val to = hi.coerceIn(from, text.length)
        val before = text.substring(0, from)
        val after = text.substring(to)
        val lead = if (before.isEmpty() || before.endsWith("\n")) "" else "\n"
        val tail = if (after.startsWith("\n")) "" else "\n"
        return Edit(before + lead + block + tail + after, before.length + lead.length + block.length + 1)
    }

    fun color(text: String, lo: Int, hi: Int, css: String, highlight: Boolean): Edit =
        if (highlight) wrap(text, lo, hi, "<mark style=\"background: $css\">", "</mark>")
        else wrap(text, lo, hi, "<span style=\"color: $css\">", "</span>")

    /** The list, heading or quote markers any line may start with. */
    private val marker = Regex("""^(\s*)(#{1,6}\s+|[-*+]\s+\[[ xX]\]\s+|[-*+]\s+|\d+[.)]\s+|>\s?)""")
    private val bullet = Regex("""[-*+]\s+(?!\[[ xX]\]).*""")
    private val number = Regex("""\d+[.)]\s+.*""")
    private val check = Regex("""[-*+]\s+\[[ xX]\].*""")

    /** Make the selected lines [block], or plain text again when they all are already. */
    fun toggle(text: String, lo: Int, hi: Int, block: Block): Edit {
        val lines = text.split("\n").toMutableList()
        val first = line(lo, lines)
        val last = max(line(if (lo == hi) lo else hi - 1, lines), first)
        fun isBlock(l: String): Boolean {
            val s = l.trim(' ', '\t')
            return when (block) {
                is Block.Heading -> s.startsWith("#".repeat(block.level) + " ")
                Block.Bullets -> bullet.matches(s)
                Block.Numbers -> number.matches(s)
                Block.Checklist -> check.matches(s)
                Block.Quote -> s.startsWith(">")
            }
        }
        // Blank lines inside a selection of several are left alone.
        val touched = (first..last).filter { first == last || lines[it].isNotBlank() }
        val off = touched.all { isBlock(lines[it]) }
        var oldMarker = 0
        var newMarker = 0
        for ((n, i) in touched.withIndex()) {
            val s = lines[i]
            val spaces = s.takeWhile { it == ' ' }.length
            val m = marker.find(s)
            val indent = m?.groupValues?.get(1)?.length ?: spaces
            val length = m?.value?.length ?: spaces
            val prefix = if (off) "" else if (block == Block.Numbers) "${n + 1}. " else block.prefix
            lines[i] = " ".repeat(indent) + prefix + s.drop(length)
            if (i == first) {
                oldMarker = length
                newMarker = indent + prefix.length
            }
        }
        val joined = lines.joinToString("\n")
        // Lines before the first are as they were, so it starts where it did.
        val start = lines.take(first).sumOf { it.length + 1 }
        if (first == last) {
            val end = start + lines[first].length
            val col = max(lo - start - oldMarker + newMarker, newMarker)
            val at = min(start + col, end)
            return Edit(joined, at, min(at + hi - lo, end))
        }
        return Edit(joined, start, lines.take(last + 1).sumOf { it.length + 1 } - 1)
    }

    /**
     * Return was typed at [at] (the new line is already in [text], ending at [at]): carry the
     * line's list on, or end the list when the line was an empty item.
     */
    fun newline(text: String, at: Int): Edit? {
        if (at <= 0 || at > text.length || text[at - 1] != '\n') return null
        val start = text.lastIndexOf('\n', at - 2).let { if (at < 2) 0 else it + 1 }
        val previous = text.substring(start, at - 1)
        val m = marker.find(previous)?.takeIf { it.value.isNotEmpty() } ?: return null
        val had = m.value
        val trimmed = had.trim(' ', '\t')
        if (trimmed.startsWith("#")) return null
        // An empty item: the list ends here, and the marker goes.
        if (previous.length == had.length || previous.trim(' ', '\t') == trimmed) return Edit(text.removeRange(start, at), start)
        val indent = " ".repeat(m.groupValues[1].length)
        val num = Regex("""^(\d+)([.)])""").find(trimmed)
        val n = num?.groupValues?.get(1)?.toLongOrNull()
        val next = when {
            n != null -> "$indent${n + 1}${num.groupValues[2]} "
            "[" in trimmed -> "$indent- [ ] "
            else -> had
        }
        return Edit(text.substring(0, at) + next + text.substring(at), at + next.length)
    }

    /** Where a single new line went in, as the offset just after it ([cursor]: where typing left it); null when that isn't what happened. */
    fun insertedNewline(old: String, new: String, cursor: Int): Int? {
        // By the cursor, which is right after it: beside another new line the two texts alone don't say which is the new one.
        val i = cursor - 1
        if (new.length != old.length + 1 || i !in new.indices || new[i] != '\n') return null
        return if (old.regionMatches(0, new, 0, i) && old.regionMatches(i, new, cursor, old.length - i)) cursor else null
    }

    private val box = Regex("""^(\s*[-*+]\s+\[)([ xX])(\])""")

    /** Tick or untick the check box on line [index]. */
    fun toggleCheck(text: String, index: Int): String? {
        val lines = text.split("\n").toMutableList()
        val m = lines.getOrNull(index)?.let(box::find) ?: return null
        val mark = if (m.groupValues[2] == " ") "x" else " "
        lines[index] = lines[index].replaceRange(m.range, m.groupValues[1] + mark + m.groupValues[3])
        return lines.joinToString("\n")
    }

    /** The note's title as the computer takes it: its first line with words in it, without markdown. */
    fun title(body: String): String {
        for (line in body.split("\n")) {
            val s = line.replaceFirst(marker, "").replace(Regex("<[^>]+>"), "").replace(Regex("[*_~`]"), "").trim(' ', '\t')
            if (s.isNotEmpty()) return s.take(80)
        }
        return "Untitled"
    }

    private fun line(offset: Int, lines: List<String>): Int {
        var at = 0
        for ((i, l) in lines.withIndex()) {
            if (offset <= at + l.length) return i
            at += l.length + 1
        }
        return max(lines.size - 1, 0)
    }
}
