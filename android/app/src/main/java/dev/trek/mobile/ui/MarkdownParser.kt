package dev.trek.mobile.ui

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.foundation.text.appendInlineContent
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.withLink
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.withStyle
import dev.trek.mobile.math.MathDetect

/** Markdown's blocks, as the computer's transcript and the iPhone read them. */
sealed interface MdBlock {
    data class Heading(val level: Int, val text: String) : MdBlock
    data class Paragraph(val text: String) : MdBlock
    /** Display maths: a formula of its own, and the source it was written as. */
    data class Math(val tex: String, val source: String) : MdBlock
    /** `---`, `***` or `___` on a line of its own. */
    data object Rule : MdBlock
    data class Listed(val list: MdList) : MdBlock
    /** Consecutive `>` lines: one quote, holding blocks of its own. */
    data class Quote(val blocks: List<MdBlock>) : MdBlock
    /**
     * A fenced block: what follows its fence, its text, and whether its closing fence is written
     * (an answer still streaming, or one cut short, leaves it open).
     */
    data class Code(val lang: String, val text: String, val closed: Boolean = true) : MdBlock
    /** A table: the header's cells set the width; each column leads, centres or trails. */
    data class Table(val header: List<String>, val align: List<Align>, val rows: List<List<String>>) : MdBlock
    /** Pictures (`![shot](docs/shot.png)`), on a line of their own or under the text they were written in. */
    data class Images(val pictures: List<MediaLink>) : MdBlock
    /** A line that's one link to a video file (`[demo](clip.mp4)`): a card that plays it. */
    data class Video(val link: MediaLink) : MdBlock
    enum class Align { Leading, Center, Trailing }
}

/** A bullet or numbered list. `start`: the number its first item was written with. `loose`: blank lines between its items, or inside one. */
data class MdList(val ordered: Boolean, val start: Int = 1, val loose: Boolean = false, val items: List<MdItem>)

/** One item: its blocks (text, and whatever is nested under it), and for a task (`- [x]`) whether it's done. */
data class MdItem(val task: Boolean?, val blocks: List<MdBlock>)

/**
 * The block parser (the iPhone's `MarkdownParser.swift`, after the computer's `md.rs`): rules, ATX
 * and setext headings, lists with their start number, nesting, loose items and task boxes, quotes
 * over several lines, fences that close only on their own kind and length, tables, and pictures
 * wherever they're written. Not read: indented code (four spaces), HTML blocks and link reference
 * definitions.
 */
object MarkdownParser {
    /** One line of the text, within the container being read: what's left of its indentation, and the text after it. */
    internal class Line private constructor(
        /** The line as written (no line break), from which a code block takes its text. */
        val raw: String,
        /** Where its text starts in [raw], past the leading spaces and tabs. */
        val start: Int,
        /** Columns of leading whitespace left, after what the containers around it took. */
        var indent: Int,
        /** Columns the containers took. */
        val taken: Int,
        /** It carries on a paragraph from outside its container (CommonMark's lazy continuation). */
        var lazy: Boolean,
    ) {
        /** The text after the indentation (trailing spaces kept: two of them break a line). */
        val text: String get() = raw.substring(start)
        val isBlank: Boolean get() = start == raw.length

        /** The line inside a container that takes `columns` of its indentation. */
        fun dropping(columns: Int): Line {
            val n = minOf(columns, indent)
            return Line(raw, start, indent - n, taken + n, lazy)
        }

        /**
         * The line as a code block shows it: as written, less the columns its containers and its
         * fence's own indentation took (a tab cut through becomes the spaces left of it).
         */
        fun literal(dropping: Int): String {
            val total = taken + minOf(dropping, indent)
            if (total == 0) return raw
            var col = 0
            var at = 0
            while (at < start && col < total) {
                col += if (raw[at] == '\t') 4 - col % 4 else 1
                at++
            }
            return " ".repeat(maxOf(0, col - total)) + raw.substring(at)
        }

        companion object {
            fun of(line: String): Line {
                val raw = line.removeSuffix("\r")
                var col = 0
                var at = 0
                while (at < raw.length) {
                    when (raw[at]) {
                        ' ' -> col += 1
                        '\t' -> col += 4 - col % 4
                        else -> break
                    }
                    at++
                }
                // Blank: nothing of it counts.
                if (raw.substring(at).all { it == ' ' || it == '\t' || it == '\u000B' || it == '\u000C' }) return Line(raw, raw.length, 0, 0, false)
                return Line(raw, at, col, 0, false)
            }
        }
    }

    /** A list item's marker: `-`, `*`, `+`, `•`, or a number and `.` or `)`. */
    internal class Marker(val ordered: Boolean, val number: Int, val delimiter: Char, val width: Int, val content: Line)

    /** An opening fence: its character, its length and what follows it. */
    internal class Fence(val char: Char, val count: Int, val info: String)

    internal fun fenceOpen(s: String): Fence? {
        val c = s.firstOrNull() ?: return null
        if (c != '`' && c != '~') return null
        val n = s.takeWhile { it == c }.length
        if (n < 3) return null
        val info = s.substring(n).trim(' ', '\t')
        // A backtick fence's info string has no backticks: that's code in a line.
        if (c == '`' && '`' in info) return null
        return Fence(c, n, info)
    }

    /** `s` closes `fence`: its character alone, at least as many of it. */
    internal fun fenceCloses(s: String, fence: Fence): Boolean {
        val n = s.takeWhile { it == fence.char }.length
        return n >= fence.count && s.substring(n).all { it == ' ' || it == '\t' }
    }

    /** `# Title`: one to six `#`, then a space (or nothing). `#128` is text. */
    internal fun heading(s: String): Pair<Int, String>? {
        val level = s.takeWhile { it == '#' }.length
        if (level !in 1..6) return null
        val rest = s.substring(level)
        if (rest.isNotEmpty() && rest[0] != ' ' && rest[0] != '\t') return null
        var text = rest.trim(' ', '\t')
        // A closing run of `#` is decoration: "## Title ##".
        val closing = text.takeLastWhile { it == '#' }.length
        if (closing > 0) {
            val before = text.dropLast(closing)
            if (before.isEmpty() || before.last() == ' ' || before.last() == '\t') text = before.trim(' ', '\t')
        }
        return level to text
    }

    /** `---`, `***`, `___` (spaces between allowed): a rule. */
    internal fun isRule(s: String): Boolean {
        val c = s.firstOrNull() ?: return false
        if (c != '-' && c != '*' && c != '_') return false
        var n = 0
        for (b in s) {
            if (b == c) n++ else if (b != ' ' && b != '\t') return false
        }
        return n >= 3
    }

    /** The line under a paragraph that makes it a heading: `===` (1) or `---` (2). */
    internal fun setext(s: String): Int? {
        val c = s.firstOrNull() ?: return null
        if (c != '=' && c != '-') return null
        val n = s.takeWhile { it == c }.length
        return if (s.substring(n).all { it == ' ' || it == '\t' }) (if (c == '=') 1 else 2) else null
    }

    internal fun marker(line: Line): Marker? {
        val s = line.text
        val first = s.firstOrNull() ?: return null
        var ordered = false
        var number = 0
        var delimiter = first
        var length = 1
        when {
            first == '-' || first == '*' || first == '+' -> Unit
            first == '•' -> delimiter = '\u0000'
            first in '0'..'9' -> {
                val digits = s.takeWhile { it in '0'..'9' }.length
                if (digits > 9 || digits >= s.length) return null
                val d = s[digits]
                if (d != '.' && d != ')') return null
                ordered = true
                number = s.substring(0, digits).toIntOrNull() ?: 0
                delimiter = d
                length = digits + 1
            }
            else -> return null
        }
        val after = s.substring(length)
        if (after.isNotEmpty() && after[0] != ' ' && after[0] != '\t') return null
        // The content starts after the spaces that follow the marker: up to four; with more (or
        // none, on an empty item), one.
        var spaces = 0
        var col = line.indent + line.taken + length
        var at = 0
        while (at < after.length && (after[at] == ' ' || after[at] == '\t')) {
            val w = if (after[at] == '\t') 4 - col % 4 else 1
            spaces += w
            col += w
            at++
        }
        val blank = at == after.length
        if (blank || spaces > 4) {
            val content = Line.of(if (blank) "" else after.substring(1))
            if (!blank) content.indent = spaces - 1
            return Marker(ordered, number, delimiter, length + 1, content)
        }
        return Marker(ordered, number, delimiter, length + spaces, Line.of(after.substring(at)))
    }

    /** `line` starts a block of its own, so it can't carry on the paragraph before it. */
    internal fun startsBlock(line: Line): Boolean {
        val s = line.text
        if (fenceOpen(s) != null || heading(s) != null || isRule(s) || s.startsWith(">") || s.startsWith("|")) return true
        return marker(line)?.let { interrupts(it) } ?: false
    }

    /** A list may start right under a paragraph only with a bullet or a `1.`, and with something in it. */
    private fun interrupts(m: Marker) = !m.content.isBlank && (!m.ordered || m.number == 1)

    /** A paragraph could be running through `line`: it isn't a heading, a rule, a table row or a fence. */
    private fun carriesText(line: Line): Boolean {
        val s = line.text
        return !line.isBlank && fenceOpen(s) == null && heading(s) == null && !isRule(s) && !s.startsWith("|")
    }

    /** Tracks whether the lines fed to it leave a fence open. */
    private class FenceState {
        var open: Fence? = null
        /** The last line closed a fence. */
        var closedLast = false

        fun take(line: Line) {
            closedLast = false
            val f = open
            if (f != null) {
                if (fenceCloses(line.text, f)) {
                    open = null
                    closedLast = true
                }
            } else {
                fenceOpen(line.text)?.let { open = it }
            }
        }
    }

    /** Deeper than this, what's written is a paragraph: nothing nests this far on a phone's width. */
    private const val MAX_DEPTH = 16

    private class Parser {
        /** How many quotes and list items the lines being read sit inside. */
        var depth = 0

        /** The blocks inside a quote or a list item. */
        fun nested(lines: List<Line>, open: Boolean): List<MdBlock> {
            if (depth >= MAX_DEPTH) {
                val text = joined(lines)
                return if (text.isEmpty()) emptyList() else listOf(MdBlock.Paragraph(text))
            }
            depth++
            try {
                return blocks(lines, open)
            } finally {
                depth--
            }
        }

        /** The blocks of `lines`. `open`: the last line may still be being written (the text ends there). */
        fun blocks(lines: List<Line>, open: Boolean): List<MdBlock> {
            val out = mutableListOf<MdBlock>()
            val para = mutableListOf<Line>()
            val piped = mutableListOf<String>()

            fun flushTable() {
                if (piped.isEmpty()) return
                // Pipes, but not a table: the lines stay text.
                out.add(MarkdownParser.table(piped) ?: MdBlock.Paragraph(piped.joinToString(" ")))
                piped.clear()
            }
            fun flush() {
                if (para.isNotEmpty()) {
                    out.addAll(paragraph(para))
                    para.clear()
                }
                flushTable()
            }

            var i = 0
            while (i < lines.size) {
                val line = lines[i]
                if (line.isBlank) {
                    flush()
                    i++
                    continue
                }
                val s = line.text
                val last = open && i == lines.size - 1

                if (s.startsWith("|")) {
                    if (piped.isEmpty()) flush()
                    piped.add(s.trim(' ', '\t'))
                    i++
                    continue
                } else if (piped.isNotEmpty()) {
                    flushTable()
                }

                val fence = fenceOpen(s)
                if (fence != null) {
                    flush()
                    val body = mutableListOf<String>()
                    var closed = false
                    i++
                    while (i < lines.size) {
                        if (fenceCloses(lines[i].text, fence)) {
                            closed = true
                            i++
                            break
                        }
                        body.add(lines[i].literal(line.indent))
                        i++
                    }
                    if (closed && nests(fence.info, body)) {
                        // A ```json fence inside the block: what closed was that one, so the
                        // block's own closing line is still to come.
                        var j = i
                        while (j < lines.size && lines[j].isBlank) j++
                        if (j < lines.size && fenceCloses(lines[j].text, fence)) i = j + 1
                        // A page's inner fence isn't part of the page.
                        if (firstWord(fence.info) == "trek-html") repeat(body.indexOfFirst { it.isNotBlank() } + 1) { body.removeAt(0) }
                    }
                    out.add(MdBlock.Code(fence.info, body.joinToString("\n"), closed))
                    continue
                }

                // A paragraph with `===` or `---` under it is a heading. Not while that line is
                // still being written: "-" may be a bullet on its way.
                val level = if (para.isNotEmpty() && !line.lazy && !last) setext(s) else null
                if (level != null) {
                    val text = joined(para)
                    para.clear()
                    out.add(MdBlock.Heading(level, text))
                    i++
                    continue
                }

                val h = heading(s)
                if (h != null) {
                    flush()
                    if (h.second.isNotEmpty()) out.add(MdBlock.Heading(h.first, h.second))
                    i++
                    continue
                }

                if (isRule(s)) {
                    flush()
                    out.add(MdBlock.Rule)
                    i++
                    continue
                }

                if (s.startsWith(">")) {
                    flush()
                    val inner = mutableListOf<Line>()
                    val state = FenceState()
                    while (i < lines.size) {
                        val l = lines[i]
                        if (l.text.startsWith(">")) {
                            var rest = l.text.substring(1)
                            if (rest.startsWith(" ")) rest = rest.substring(1)
                            val quoted = Line.of(rest)
                            state.take(quoted)
                            inner.add(quoted)
                        } else if (!l.isBlank && state.open == null && !state.closedLast && inner.lastOrNull()?.let(::carriesText) == true && !startsBlock(l)) {
                            // A quote's paragraph may run on without its `>`.
                            inner.add(Line.of(l.text).also { it.lazy = true })
                        } else {
                            break
                        }
                        i++
                    }
                    out.add(MdBlock.Quote(nested(inner, open && i == lines.size)))
                    continue
                }

                val m = marker(line)
                if (m != null && (para.isEmpty() || interrupts(m))) {
                    flush()
                    val (list, next) = list(lines, i, m, open)
                    out.add(MdBlock.Listed(list))
                    i = next
                    continue
                }

                para.add(line)
                i++
            }
            flush()
            return out
        }

        /** The list that starts at `lines[from]`, and the first line after it. */
        fun list(lines: List<Line>, from: Int, first: Marker, open: Boolean): Pair<MdList, Int> {
            val items = mutableListOf<MdItem>()
            var loose = false
            var current = first
            var i = from
            while (true) {
                val base = lines[i].indent
                val body = mutableListOf(current.content)
                val state = FenceState()
                state.take(current.content)
                var j = i + 1
                var blanks = 0
                var spaced = false
                while (j < lines.size) {
                    val l = lines[j]
                    if (l.isBlank) {
                        blanks++
                        j++
                        continue
                    }
                    // In the item: indented to its content. Two columns past the marker is taken
                    // for that too, as agents write sub-bullets and code under "1." (CommonMark
                    // wants three there, and would end the list).
                    if (l.indent - base >= 2) {
                        if (blanks > 0) {
                            if (state.open == null) spaced = true
                            repeat(blanks) { body.add(Line.of("")) }
                            blanks = 0
                        }
                        val inside = l.dropping(base + current.width)
                        state.take(inside)
                        body.add(inside)
                        j++
                        continue
                    }
                    if (blanks == 0 && state.open == null && !state.closedLast && carriesText(body.last()) && !siblingOrBlock(l, first)) {
                        body.add(Line.of(l.text).also { it.lazy = true })
                        j++
                        continue
                    }
                    break
                }
                var task: Boolean? = null
                taskBox(body[0].text)?.let { (done, rest) ->
                    task = done
                    body[0] = Line.of(rest)
                }
                val ends = j == lines.size && blanks == 0
                items.add(MdItem(task, nested(body, open && ends)))
                if (spaced) loose = true
                // Another item of this list?
                val next = if (j < lines.size && lines[j].indent - base < 2 && !isRule(lines[j].text)) marker(lines[j]) else null
                if (next != null && next.ordered == first.ordered && next.delimiter == first.delimiter) {
                    if (blanks > 0) loose = true
                    current = next
                    i = j
                    continue
                }
                return MdList(first.ordered, first.number, loose, items) to (j - blanks)
            }
        }

        /** `line`, right under an item's paragraph, is the list's next item or a block of its own rather than more of the paragraph. */
        private fun siblingOrBlock(line: Line, list: Marker): Boolean {
            val m = marker(line)
            if (m != null && !isRule(line.text) && m.ordered == list.ordered && m.delimiter == list.delimiter) return true
            return startsBlock(line)
        }
    }

    /** `[ ]` or `[x]` at the start of a list item: a task (done or not), and the text after its box. */
    internal fun taskBox(s: String): Pair<Boolean, String>? {
        if (s.length < 3 || s[0] != '[' || s[2] != ']' || s[1] !in " xX") return null
        if (s.length > 3 && s[3] != ' ' && s[3] != '\t') return null
        return (s[1] != ' ') to s.substring(3).trimStart(' ', '\t')
    }

    /** A paragraph's lines as one text: a space where a line ends, a line break where it ends in two spaces or a backslash. */
    internal fun joined(lines: List<Line>): String {
        val out = StringBuilder()
        lines.forEachIndexed { n, line ->
            var s = line.text
            val isLast = n == lines.size - 1
            var hard = false
            if (!isLast) {
                if (s.endsWith("  ")) {
                    hard = true
                } else if (s.endsWith("\\") && !s.endsWith("\\\\")) {
                    hard = true
                    s = s.dropLast(1)
                }
            }
            out.append(s.trim(' ', '\t'))
            if (!isLast) out.append(if (hard) "\n" else " ")
        }
        return out.toString()
    }

    /** A paragraph's blocks: its text, with its pictures drawn under the text they follow. */
    private fun paragraph(lines: List<Line>): List<MdBlock> {
        if (lines.size == 1) MediaLink.images(joined(lines))?.let { return listOf(MdBlock.Images(it)) }
        if (lines.size == 1) MediaLink.video(joined(lines))?.let { return listOf(MdBlock.Video(it)) }
        if (lines.size > 1) {
            // Pictures on the line after some text, with no blank line between: drawn under it.
            MediaLink.images(joined(listOf(lines.last())))?.let {
                return words(joined(lines.dropLast(1))) + MdBlock.Images(it)
            }
        }
        return words(joined(lines))
    }

    /** A paragraph's text: display maths in it is set on its own, between the text around it. */
    private fun words(text: String): List<MdBlock> {
        val parts = MathDetect.splitDisplay(text) ?: return listOf(MdBlock.Paragraph(text))
        return parts.map {
            when (it) {
                is MathDetect.Part.Words -> MdBlock.Paragraph(it.text)
                is MathDetect.Part.Formula -> MdBlock.Math(it.tex, it.source)
            }
        }
    }

    /** A fence's first word: what kind of block it is. */
    fun firstWord(info: String): String = info.trim().split(Regex("\\s+")).first()

    /**
     * A `trek-viz` or `trek-html` block whose first line opens another fence (```json): read
     * without it, but its closing line comes twice.
     */
    private fun nests(info: String, body: List<String>): Boolean {
        val kind = firstWord(info)
        if (kind != "trek-viz" && kind != "trek-html") return false
        val first = body.firstOrNull { it.isNotBlank() }?.trimStart() ?: return false
        return (first.startsWith("```") || first.startsWith("~~~")) && first.any { it.isLetter() }
    }

    /** `src`'s blocks. A formula written over several lines is read as one line, so it stays whole. */
    fun blocks(src: String): List<MdBlock> =
        Parser().blocks(MathDetect.joinLines(src.replace("\r\n", "\n")).split('\n').map { Line.of(it) }, open = true)

    /** Lines that start with "|": a table when the second is a separator row, else null. */
    fun table(run: List<String>): MdBlock.Table? {
        if (run.size < 2 || !isSeparator(run[1])) return null
        val header = cells(run[0])
        val n = header.size
        val align = cells(run[1]).map {
            val a = it.trim()
            when {
                a.startsWith(":") && a.endsWith(":") && a.length > 1 -> MdBlock.Align.Center
                a.endsWith(":") -> MdBlock.Align.Trailing
                else -> MdBlock.Align.Leading
            }
        }.let { it.take(n) + List((n - it.size).coerceAtLeast(0)) { MdBlock.Align.Leading } }
        val rows = run.drop(2).map { row -> cells(row).let { it.take(n) + List((n - it.size).coerceAtLeast(0)) { "" } } }
        return MdBlock.Table(header, align, rows)
    }

    private fun isSeparator(line: String): Boolean = '-' in line && line.all { it in "|-: \t" }

    /** A row's cells: split on "|" outside code, "\|" a pipe of its own. */
    fun cells(line: String): List<String> {
        var s = line.trim().removePrefix("|")
        if (s.endsWith("|") && !s.endsWith("\\|")) s = s.dropLast(1)
        val out = mutableListOf<String>()
        val cur = StringBuilder()
        var code = false
        var i = 0
        while (i < s.length) {
            val ch = s[i]
            when {
                ch == '\\' && i + 1 < s.length -> { cur.append(s[i + 1]); i += 2; continue }
                ch == '`' -> { code = !code; cur.append(ch) }
                ch == '|' && !code -> { out.add(cur.toString().trim()); cur.clear() }
                else -> cur.append(ch)
            }
            i++
        }
        out.add(cur.toString().trim())
        return out
    }

    /** A code block's label: the fence's first word, bare and lowercased, or "code". */
    fun codeLabel(fence: String): String =
        fence.trim().split(Regex("\\s+")).first().filterNot { it in "{}." }.split(',').first().lowercase().ifEmpty { "code" }

    /**
     * Inline: `code`, **bold**, *italic* / _italic_, [text](url). With `ink`, code that reads as a
     * file or folder is a file chip: its icon (inline content [BADGE_PREFIX] + path) and its name
     * in `ink(path)`, tagged [FILE_TAG] with its path.
     */
    /** Where a link's `(` that ends before `from` closes: parentheses in it are balanced, so a path
     *  like `A wood (shipped).png` is read whole. -1 when it doesn't close on its line. */
    private fun linkEnd(text: String, from: Int): Int {
        var depth = 0
        var i = from
        while (i < text.length) {
            when (text[i]) {
                '\n' -> return -1
                '\\' -> i++
                '(' -> depth++
                ')' -> if (depth == 0) return i else depth--
            }
            i++
        }
        return -1
    }

    /** A link's destination without the `<…>` around it or a title after it. */
    private fun destination(raw: String): String {
        var d = raw.trim()
        Regex("""^(.*\S)\s+(?:"[^"]*"|'[^']*')$""").matchEntire(d)?.let { d = it.groupValues[1] }
        if (d.startsWith("<") && d.endsWith(">")) d = d.substring(1, d.length - 1)
        return d
    }

    fun inline(text: String, code: SpanStyle, link: SpanStyle, ink: ((String) -> Color)? = null): AnnotatedString = buildAnnotatedString {
        var i = 0
        while (i < text.length) {
            val c = text[i]
            if (c == '`') {
                val end = text.indexOf('`', i + 1)
                if (end > i) {
                    val body = text.substring(i + 1, end)
                    if (ink != null && FileType.looksLikePath(body)) {
                        pushStringAnnotation(FILE_TAG, body)
                        withStyle(code) {
                            append(CHIP_ROOM)
                            appendInlineContent(BADGE_PREFIX + body)
                            // A narrow no-break space: the badge never wraps away from the name.
                            append("\u202F")
                            // Word joiners after slashes and hyphens: a path breaks only where it must.
                            withStyle(SpanStyle(color = ink(body))) {
                                append(body.replace("/", "/\u2060").replace("-", "\u2060-\u2060"))
                            }
                            append(CHIP_ROOM)
                        }
                        pop()
                    } else {
                        // Tagged, so the reader can draw its chip behind it. A narrow no-break space
                        // at each end gives the chip room inside the run, so it never covers the
                        // spaces beside it.
                        pushStringAnnotation(CODE_TAG, "")
                        withStyle(code) { append(CHIP_ROOM + body + CHIP_ROOM) }
                        pop()
                    }
                    i = end + 1; continue
                }
            }
            if (text.startsWith("**", i)) {
                val end = text.indexOf("**", i + 2)
                if (end > i + 2) { withStyle(SpanStyle(fontWeight = FontWeight.SemiBold)) { append(inline(text.substring(i + 2, end), code, link, ink)) }; i = end + 2; continue }
            }
            if (text.startsWith("~~", i)) {
                val end = text.indexOf("~~", i + 2)
                if (end > i + 2) { withStyle(SpanStyle(textDecoration = TextDecoration.LineThrough)) { append(inline(text.substring(i + 2, end), code, link, ink)) }; i = end + 2; continue }
            }
            // An underscore inside a word is part of it (a file's name), not emphasis.
            if ((c == '*' || (c == '_' && text.getOrNull(i - 1)?.isLetterOrDigit() != true)) && i + 1 < text.length && !text[i + 1].isWhitespace()) {
                var end = text.indexOf(c, i + 1)
                while (c == '_' && end >= 0 && text.getOrNull(end + 1)?.isLetterOrDigit() == true) end = text.indexOf(c, end + 1)
                if (end > i + 1 && !text[end - 1].isWhitespace()) { withStyle(SpanStyle(fontStyle = FontStyle.Italic)) { append(text.substring(i + 1, end)) }; i = end + 1; continue }
            }
            if (c == '[') {
                val close = text.indexOf("](", i)
                val end = if (close > 0) linkEnd(text, close + 2) else -1
                if (close > i && end > close) {
                    val label = text.substring(i + 1, close)
                    val url = destination(text.substring(close + 2, end))
                    if (url.startsWith("http://") || url.startsWith("https://")) {
                        withLink(LinkAnnotation.Url(url, TextLinkStyles(link))) { append(label) }
                    } else {
                        withStyle(link) { append(label) }
                    }
                    i = end + 1
                    continue
                }
            }
            append(c)
            i++
        }
    }
}

/** The tag on inline code runs: [CodeChipText] draws a chip behind each. */
const val CODE_TAG = "code"

/** The tag on a file chip's run, with its path: [CodeChipText] draws its icon and a chip of its type's colour. */
const val FILE_TAG = "file"

/** Inline content ids of file chips' icons: this, then the path. */
const val BADGE_PREFIX = "fi:"

/** The room inside each end of an inline code chip: a narrow no-break space. */
const val CHIP_ROOM = "\u202F"
