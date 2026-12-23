package dev.trek.mobile.math

/**
 * Where an answer writes maths: `$…$` and `\(…\)` in a line of text, `$$…$$` and `\[…\]` set on
 * their own. Found in the Markdown source before Markdown reads it, since Markdown takes `\[` for
 * an escaped bracket and `\\` for an escaped backslash. Trek on iPhone's rules (MathDetect.swift),
 * byte for byte, so this phone finds the formulas the iPhone and the computer do.
 *
 * Dollars are also money and shell variables, so a single `$` only opens maths the way Pandoc has
 * it: not followed by a space, closed by a `$` that isn't preceded by a space or followed by a
 * digit ("costs $5 and $10" stays prose). Code (fenced blocks and code spans) is never maths, and
 * an escaped `\$` is a dollar.
 */
object MathDetect {
    /** How a formula is delimited. */
    enum class Delim(val open: String, val close: String) {
        Dollar("$", "$"),
        Dollars("$$", "$$"),
        Paren("\\(", "\\)"),
        Bracket("\\[", "\\]");

        /** Display maths: set on its own line, centred. */
        val display: Boolean get() = this == Dollars || this == Bracket
    }

    /** A formula in the source, as a range of its UTF-8 bytes (delimiters included). */
    data class Region(
        val start: Int,
        val end: Int,
        val delim: Delim,
        /**
         * Its closing delimiter has arrived. An open one runs to the end of the text: an answer
         * still being written, whose formula shows as plain text until it closes.
         */
        val closed: Boolean,
    ) {
        /** The region's text, delimiters and all. */
        fun source(b: ByteArray): String = b.decodeToString(start, end)

        /**
         * The TeX between the delimiters, in [b] (the text the region was found in). Lines of a
         * formula inside a block quote lose their `>`.
         */
        fun tex(b: ByteArray): String {
            var from = start
            var to = end
            val open = delim.open.encodeToByteArray()
            val close = delim.close.encodeToByteArray()
            if (b.hasAt(from, open, to)) from += open.size
            if (closed && to - from >= close.size && b.hasAt(to - close.size, close, to)) to -= close.size
            val text = b.decodeToString(from, to)
            var lineStart = start
            while (lineStart > 0 && b[lineStart - 1] != NEWLINE) lineStart--
            val before = b.decodeToString(lineStart, start)
            val quoted = before.trimStart(' ', '\t').startsWith(">")
            if (!quoted || (from until to).none { b[it] == NEWLINE }) return text
            return text.split('\n').mapIndexed { i, line -> if (i == 0) line else unquote(line) }.joinToString("\n")
        }
    }

    fun unquote(line: String): String {
        var rest = line
        while (true) {
            val trimmed = rest.trimStart()
            if (!trimmed.startsWith(">")) return rest
            val after = trimmed.substring(1)
            rest = if (after.startsWith(" ")) after.substring(1) else after
        }
    }

    /** [text] is exactly one formula, delimiters included. */
    fun whole(text: String): Region? {
        val b = text.encodeToByteArray()
        val r = regions(b).singleOrNull() ?: return null
        return if ((r.start == 0 && r.end == b.size) || (!r.closed && r.start == 0)) r else null
    }

    /** Inline maths longer than this isn't inline maths. */
    private const val INLINE_MAX = 2000

    fun regions(source: String): List<Region> = regions(source.encodeToByteArray())

    /** Every formula in [b] (UTF-8), in order. */
    fun regions(b: ByteArray): List<Region> {
        val fences = fences(b)
        var f = 0
        val out = ArrayList<Region>()
        // `\[` openers before this offset can't close: an earlier one scanned to the end of its
        // paragraph without finding a closer, and a later one's scan is a part of that. (The
        // desktop's detect.rs does the same; `$$` can't repeat the failure.)
        var deadBracket = 0
        var i = 0
        while (i < b.size) {
            while (f < fences.size && fences[f].last < i) f++
            if (f < fences.size && fences[f].first <= i) {
                i = fences[f].last + 1
                continue
            }
            val nextFence = if (f < fences.size) fences[f].first else b.size
            when (b[i]) {
                BACKSLASH -> {
                    val delim = when (b.getOrNull(i + 1)) {
                        PAREN_OPEN -> Delim.Paren
                        BRACKET_OPEN -> Delim.Bracket
                        else -> null
                    }
                    if (delim == Delim.Bracket && i < deadBracket) {
                        i += 2
                    } else if (delim != null) {
                        val dead = Dead()
                        val region = closing(b, i, delim, nextFence, dead)
                        if (region != null) {
                            i = region.end
                            out.add(region)
                        } else {
                            if (delim == Delim.Bracket) deadBracket = maxOf(deadBracket, dead.at)
                            i += 2
                        }
                    } else {
                        // An escape: whatever it escapes is literal.
                        i += 1 + if (i + 1 < b.size) charLen(b, i + 1) else 0
                    }
                }
                BACKTICK -> {
                    val run = runOf(b, i, BACKTICK)
                    i = codeSpanEnd(b, i, run, nextFence) ?: (i + run)
                }
                DOLLAR -> {
                    val delim = if (b.getOrNull(i + 1) == DOLLAR) Delim.Dollars else Delim.Dollar
                    val region = closing(b, i, delim, nextFence)
                    if (region != null) {
                        i = region.end
                        out.add(region)
                    } else {
                        i += delim.open.length
                    }
                }
                else -> i += charLen(b, i)
            }
        }
        return out
    }

    private const val NEWLINE: Byte = 10
    private const val BACKSLASH: Byte = 92
    private const val BACKTICK: Byte = 96
    private const val DOLLAR: Byte = 36
    private const val PAREN_OPEN: Byte = 40
    private const val BRACKET_OPEN: Byte = 91
    private const val QUOTE: Byte = 62

    private fun ByteArray.hasAt(at: Int, part: ByteArray, limit: Int): Boolean =
        at >= 0 && at + part.size <= limit && part.indices.all { this[at + it] == part[it] }

    /** The length of the UTF-8 sequence starting at [i] (1 for a stray continuation byte). */
    private fun charLen(b: ByteArray, i: Int): Int {
        val c = b[i].toInt() and 0xFF
        val n = if (c < 0x80) 1 else if (c >= 0xF0) 4 else if (c >= 0xE0) 3 else if (c >= 0xC0) 2 else 1
        return minOf(n, b.size - i)
    }

    private fun runOf(b: ByteArray, i: Int, c: Byte): Int {
        var n = 0
        while (i + n < b.size && b[i + n] == c) n++
        return n
    }

    private fun isSpace(c: Byte): Boolean = c.toInt().let { it == 32 || it == 9 || it == 10 || it == 12 || it == 13 }

    /**
     * Where the code span opened by [run] backticks at [i] ends: past a run of exactly as many,
     * before a blank line or [limit] (a fence).
     */
    private fun codeSpanEnd(b: ByteArray, i: Int, run: Int, limit: Int): Int? {
        var j = i + run
        while (j < limit) {
            if (b[j] == BACKTICK) {
                val n = runOf(b, j, BACKTICK)
                if (n == run) return j + n
                j += n
            } else if (b[j] == NEWLINE && blankLineAfter(b, j)) {
                return null
            } else {
                j++
            }
        }
        return null
    }

    /** The line after the line ending at [nl] is blank (or a quote's empty line), or there is none. */
    private fun blankLineAfter(b: ByteArray, nl: Int): Boolean {
        var k = nl + 1
        while (k < b.size && b[k] != NEWLINE) {
            val c = b[k].toInt()
            if (!(c == 32 || c == 9 || c == 13 || c == 62)) return false
            k++
        }
        return true
    }

    /** A line that starts a list item or heading: inline maths can't run into one. */
    private fun startsBlock(b: ByteArray, from: Int): Boolean {
        var end = from
        while (end < b.size && b[end] != NEWLINE) end++
        var at = from
        while (at < end && isSpace(b[at])) at++
        if (at < end && b[at] == QUOTE) {
            at++
            while (at < end && isSpace(b[at])) at++
        }
        val n = end - at
        fun c(i: Int) = b[at + i].toInt()
        if (n >= 2 && (c(0) == 45 || c(0) == 42 || c(0) == 43) && c(1) == 32) return true
        if (n >= 1 && c(0) == 35) return true
        var digits = 0
        while (digits < n && c(digits) in 48..57) digits++
        return digits > 0 && digits + 1 < n && (c(digits) == 46 || c(digits) == 41) && c(digits + 1) == 32
    }

    private fun trimmedEmpty(b: ByteArray, from: Int, to: Int): Boolean = b.decodeToString(from, to).isBlank()

    /** How far a scan that found no closer got. */
    private class Dead(var at: Int = 0)

    /**
     * The formula [delim] opens at [i], if it closes; or, when the text ends first (an answer
     * still being written), the open one running to its end. `$` never stays open: it's as often
     * money as maths.
     */
    private fun closing(b: ByteArray, i: Int, delim: Delim, limit: Int, dead: Dead = Dead()): Region? {
        val start = i + delim.open.length
        if (delim == Delim.Dollar && (start >= b.size || isSpace(b[start]))) return null
        val inline = !delim.display
        val closeStart = delim.close[0].code.toByte()
        var j = start
        while (j < limit) {
            if (inline && j - start > INLINE_MAX) return null
            val c = b[j]
            if (c == BACKSLASH) {
                if (closeStart == BACKSLASH && j + 1 < b.size && b[j + 1] == delim.close[1].code.toByte()) {
                    return if (trimmedEmpty(b, start, j)) null else Region(i, j + 2, delim, true)
                }
                j += 1 + if (j + 1 < b.size) charLen(b, j + 1) else 0
            } else if (c == DOLLAR && (delim == Delim.Dollar || delim == Delim.Dollars)) {
                if (delim == Delim.Dollars) {
                    if (j + 1 < b.size && b[j + 1] == DOLLAR) {
                        return if (trimmedEmpty(b, start, j)) null else Region(i, j + 2, delim, true)
                    }
                    j++
                    continue
                }
                // A single dollar closes, or it was never maths.
                return if (dollarCloses(b, start, j)) Region(i, j + 1, delim, true) else null
            } else if (c == NEWLINE) {
                if (blankLineAfter(b, j)) {
                    dead.at = j
                    // A paragraph can't hold a formula past its end; if this is the end of the
                    // text, the formula is still being written.
                    val restBlank = (j until b.size).all { isSpace(b[it]) }
                    return if (restBlank && delim != Delim.Dollar && limit == b.size) openRegion(b, i, delim) else null
                }
                if (inline && startsBlock(b, j + 1)) return null
                j++
            } else {
                j += charLen(b, j)
            }
        }
        dead.at = limit
        return if (delim != Delim.Dollar && limit == b.size) openRegion(b, i, delim) else null
    }

    /** The formula [delim] opened at [i] and hasn't closed, to the end of the text. */
    private fun openRegion(b: ByteArray, i: Int, delim: Delim): Region {
        var end = b.size
        while (end > 0 && isSpace(b[end - 1])) end--
        return Region(i, maxOf(end, i + delim.open.length), delim, false)
    }

    /**
     * The `$` at [j] closes the one before [start]: something between, no space before it, and no
     * digit after it ("$5 and $10"). A letter right after it is only allowed after a letter, digit
     * or bracket: `$n$th`, not `$PATH:$HOME`.
     */
    private fun dollarCloses(b: ByteArray, start: Int, j: Int): Boolean {
        if (j == start) return false
        val before = b[j - 1].toInt()
        if (isSpace(b[j - 1])) return false
        if (j + 1 >= b.size) return true
        val c = b[j + 1].toInt()
        if (c in 48..57) return false
        fun alpha(x: Int) = x in 65..90 || x in 97..122
        if (alpha(c) || c == 95) {
            return alpha(before) || before in 48..57 || before == 125 || before == 41 || before == 93 || before == 39
        }
        return true
    }

    private class Fence(val from: Int, val c: Byte, val n: Int)

    /** The fenced code blocks in [b], as byte ranges; one never closed runs to the end. */
    private fun fences(b: ByteArray): List<IntRange> {
        val out = ArrayList<IntRange>()
        var open: Fence? = null
        var offset = 0
        while (offset < b.size) {
            val start = offset
            var nl = start
            while (nl < b.size && b[nl] != NEWLINE) nl++
            offset = if (nl < b.size) nl + 1 else b.size
            val body = fenceBody(b, start, offset)
            val marker = fenceMarker(b, body, offset)
            val o = open
            if (o != null) {
                if (marker != null && marker.first == o.c && marker.second >= o.n && (body + marker.second until offset).all { isSpace(b[it]) }) {
                    out.add(o.from until offset)
                    open = null
                }
            } else if (marker != null) {
                val (c, n) = marker
                // A backtick fence's info string has no backticks.
                if (c == BACKTICK && (body + n until offset).any { b[it] == BACKTICK }) continue
                open = Fence(start, c, n)
            }
        }
        open?.let { out.add(it.from until b.size) }
        return out
    }

    /** Where a line starts once its quote markers, list marker and indent are passed. */
    private fun fenceBody(b: ByteArray, start: Int, end: Int): Int {
        var at = start
        fun space() {
            while (at < end && isSpace(b[at])) at++
        }
        space()
        while (at < end && b[at] == QUOTE) {
            at++
            space()
        }
        fun c(i: Int) = b[at + i].toInt()
        if (end - at >= 2 && (c(0) == 45 || c(0) == 42 || c(0) == 43) && c(1) == 32) {
            at += 2
            space()
            return at
        }
        var digits = 0
        while (at + digits < end && c(digits) in 48..57) digits++
        if (digits > 0 && end - at >= digits + 2 && (c(digits) == 46 || c(digits) == 41) && c(digits + 1) == 32) {
            at += digits + 2
            space()
        }
        return at
    }

    private fun fenceMarker(b: ByteArray, from: Int, end: Int): Pair<Byte, Int>? {
        if (from >= end) return null
        val c = b[from]
        if (c != BACKTICK && c.toInt() != 126) return null
        var n = 0
        while (from + n < end && b[from + n] == c) n++
        return if (n >= 3) c to n else null
    }

    // Display maths in the Markdown source.

    private fun mayHoldMaths(text: String): Boolean = text.contains('$') || text.contains("\\(") || text.contains("\\[")

    /**
     * [text] with each formula that spans lines put on one (TeX reads a line break as a space), so
     * a line-by-line Markdown reader keeps it whole: `$$` on a line of its own, then the formula,
     * then `$$`, becomes one line that is all formula.
     */
    fun joinLines(text: String): String {
        if (!text.contains('\n') || !mayHoldMaths(text)) return text
        val b = text.encodeToByteArray()
        val multi = regions(b).filter { r -> r.closed && (r.start until r.end).any { b[it] == NEWLINE } }
        if (multi.isEmpty()) return text
        val out = StringBuilder()
        var at = 0
        for (r in multi) {
            out.append(b.decodeToString(at, r.start))
            val tex = r.tex(b).split('\n', '\r').filter { it.isNotEmpty() }.joinToString(" ") { it.trim(' ', '\t') }
            out.append(r.delim.open).append(tex).append(r.delim.close)
            at = r.end
        }
        out.append(b.decodeToString(at, b.size))
        return out.toString()
    }

    /** A part of a paragraph: text, or a display formula set on its own. */
    sealed interface Part {
        data class Words(val text: String) : Part
        data class Formula(val tex: String, val source: String) : Part
    }

    /**
     * A paragraph split around the display formulas in it, when it holds any: the text before each,
     * the formula, and the text after the last.
     */
    fun splitDisplay(paragraph: String): List<Part>? {
        if (!paragraph.contains("$$") && !paragraph.contains("\\[")) return null
        val b = paragraph.encodeToByteArray()
        val display = regions(b).filter { it.closed && it.delim.display }
        if (display.isEmpty()) return null
        val out = ArrayList<Part>()
        fun words(from: Int, to: Int) {
            val t = b.decodeToString(from, to).trim(' ', '\t')
            if (t.isNotEmpty()) out.add(Part.Words(t))
        }
        var at = 0
        for (r in display) {
            words(at, r.start)
            out.add(Part.Formula(r.tex(b), r.source(b)))
            at = r.end
        }
        words(at, b.size)
        return out
    }
}
