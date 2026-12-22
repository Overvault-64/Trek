package dev.trek.mobile.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.text.InlineTextContent
import androidx.compose.material3.Icon
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import dev.trek.mobile.R
import dev.trek.mobile.math.MathBlock
import dev.trek.mobile.math.MathDetect
import dev.trek.mobile.math.MathText
import dev.trek.mobile.ui.theme.TrekType
import kotlinx.coroutines.delay
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.withLink
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Constraints
import dev.trek.mobile.ui.theme.JetBrainsMono
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.viz.VizFence

/** Markdown's blocks, as far as answers and plans use them. */
sealed interface MdBlock {
    data class Heading(val level: Int, val text: String) : MdBlock
    data class Paragraph(val text: String) : MdBlock
    data class Bullet(val marker: String, val text: String, val depth: Int) : MdBlock
    /** Display maths: a formula of its own, and the source it was written as. */
    data class Math(val tex: String, val source: String) : MdBlock
    /** [closed]: its closing fence has come. */
    data class Code(val lang: String, val text: String, val closed: Boolean = true) : MdBlock
    data class Quote(val text: String) : MdBlock
    data object Rule : MdBlock
    /** A table: the header's cells set the width; each column leads, centres or trails. */
    data class Table(val header: List<String>, val align: List<Align>, val rows: List<List<String>>) : MdBlock
    enum class Align { Leading, Center, Trailing }
}

object MarkdownParser {
    private val heading = Regex("""^(#{1,6})\s+(.*)$""")
    private val bullet = Regex("""^(\s*)([-*+]|\d+[.)])\s+(.*)$""")

    fun blocks(src: String): List<MdBlock> {
        val out = mutableListOf<MdBlock>()
        // A formula over several lines is read as one line: `$$`, the formula, `$$` stays whole.
        val lines = MathDetect.joinLines(src.replace("\r\n", "\n")).split('\n')
        var i = 0
        val para = StringBuilder()
        fun flush() {
            if (para.isNotBlank()) {
                val text = para.toString().trim()
                // Display maths in a paragraph is set on its own, between the text around it.
                val parts = MathDetect.splitDisplay(text)
                if (parts == null) out.add(MdBlock.Paragraph(text))
                else for (p in parts) out.add(
                    when (p) {
                        is MathDetect.Part.Words -> MdBlock.Paragraph(p.text)
                        is MathDetect.Part.Formula -> MdBlock.Math(p.tex, p.source)
                    },
                )
            }
            para.clear()
        }
        while (i < lines.size) {
            val line = lines[i]
            val t = line.trim()
            when {
                t.startsWith("|") -> {
                    flush()
                    val run = mutableListOf<String>()
                    while (i < lines.size && lines[i].trim().startsWith("|")) run.add(lines[i++])
                    i--
                    val table = table(run)
                    if (table != null) out.add(table) else out.add(MdBlock.Paragraph(run.joinToString(" ") { it.trim() }))
                }
                opensFence(t) -> {
                    flush()
                    val mark = t.first()
                    val ticks = t.takeWhile { it == mark }.length
                    val lang = t.drop(ticks).trim()
                    val body = mutableListOf<String>()
                    var closed = false
                    i++
                    while (i < lines.size) {
                        if (closes(lines[i], mark, ticks)) {
                            closed = true
                            break
                        }
                        body.add(lines[i])
                        i++
                    }
                    if (closed && nests(lang, body)) {
                        // A ```json fence inside the block: what closed was that one, so the
                        // block's own closing line is still to come.
                        var j = i + 1
                        while (j < lines.size && lines[j].isBlank()) j++
                        if (j < lines.size && closes(lines[j], mark, ticks)) i = j
                        // A page's inner fence isn't part of the page.
                        if (firstWord(lang) == "trek-html") repeat(body.indexOfFirst { it.isNotBlank() } + 1) { body.removeAt(0) }
                    }
                    out.add(MdBlock.Code(lang, body.joinToString("\n"), closed))
                }
                t.isEmpty() -> flush()
                t == "---" || t == "***" || t == "___" -> { flush(); out.add(MdBlock.Rule) }
                heading.matches(t) -> {
                    flush()
                    val m = heading.find(t)!!
                    out.add(MdBlock.Heading(m.groupValues[1].length, m.groupValues[2]))
                }
                bullet.matches(line) -> {
                    flush()
                    val m = bullet.find(line)!!
                    val marker = m.groupValues[2].let { if (it[0].isDigit()) it else "•" }
                    out.add(MdBlock.Bullet(marker, m.groupValues[3], m.groupValues[1].length / 2))
                }
                t.startsWith(">") -> { flush(); out.add(MdBlock.Quote(t.removePrefix(">").trim())) }
                else -> {
                    if (para.isNotEmpty()) para.append(' ')
                    para.append(t)
                }
            }
            i++
        }
        flush()
        return out
    }

    /** A closing fence: backticks only, as many as opened it or more. */
    /** Three or more backticks or tildes; backticks with another after them are code in a line. */
    private fun opensFence(t: String): Boolean =
        t.startsWith("~~~") || (t.startsWith("```") && '`' !in t.trimStart('`'))

    private fun closes(line: String, mark: Char, count: Int): Boolean {
        val t = line.trim()
        return t.length >= count && t.all { it == mark }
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

    /** Inline: `code`, **bold**, *italic* / _italic_, [text](url). */
    fun inline(text: String, code: SpanStyle, link: SpanStyle): AnnotatedString = buildAnnotatedString {
        var i = 0
        while (i < text.length) {
            val c = text[i]
            if (c == '`') {
                val end = text.indexOf('`', i + 1)
                if (end > i) {
                    // Tagged, so the reader can draw its chip behind it.
                    // A narrow no-break space at each end gives the chip room inside the run, so
                    // it never covers the spaces beside it.
                    pushStringAnnotation(CODE_TAG, "")
                    withStyle(code) { append(CHIP_ROOM + text.substring(i + 1, end) + CHIP_ROOM) }
                    pop()
                    i = end + 1; continue
                }
            }
            if (text.startsWith("**", i)) {
                val end = text.indexOf("**", i + 2)
                if (end > i + 2) { withStyle(SpanStyle(fontWeight = FontWeight.SemiBold)) { append(inline(text.substring(i + 2, end), code, link)) }; i = end + 2; continue }
            }
            if ((c == '*' || c == '_') && i + 1 < text.length && !text[i + 1].isWhitespace()) {
                val end = text.indexOf(c, i + 1)
                if (end > i + 1 && !text[end - 1].isWhitespace()) { withStyle(SpanStyle(fontStyle = FontStyle.Italic)) { append(text.substring(i + 1, end)) }; i = end + 1; continue }
            }
            if (c == '[') {
                val close = text.indexOf("](", i)
                val end = if (close > 0) text.indexOf(')', close) else -1
                if (close > i && end > close) {
                    val label = text.substring(i + 1, close)
                    val url = text.substring(close + 2, end)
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

/**
 * The agent's words as Trek on iPhone sets them: plain on the ground, Inter at 16 with room
 * between lines, code in JetBrains Mono on a soft chip, links in ember ink, code blocks in a
 * rimmed box with their language and a Copy button, maths typeset (`math/MathViews.kt`).
 */
@Composable
fun Markdown(
    text: String,
    modifier: Modifier = Modifier,
    color: Color = Trek.colors.text,
    size: Float = 16f,
    /** The answer is still being written: an open `trek-viz` block is on its way. */
    live: Boolean = false,
) {
    val c = Trek.colors
    val blocks = remember(text) { MarkdownParser.blocks(text) }
    val code = SpanStyle(fontFamily = JetBrainsMono, fontWeight = FontWeight.Medium, fontSize = (size * 0.86f * TrekType.look.conversationScale.toFloat()).sp)
    val link = SpanStyle(color = c.link)
    val body = TrekType.conversation(size, extraLine = 3f).copy(color = color)
    val read: (String) -> AnnotatedString = { MarkdownParser.inline(it, code, link) }
    Column(modifier, verticalArrangement = Arrangement.spacedBy(10.dp)) {
        for (b in blocks) when (b) {
            is MdBlock.Heading -> MathText(
                b.text,
                style = TrekType.conversation(if (b.level <= 2) size + 4f else size + 1f, FontWeight.SemiBold).copy(color = color),
                modifier = Modifier.semantics { heading() },
                inline = read,
            )
            is MdBlock.Paragraph -> MathText(b.text, style = body, inline = read)
            is MdBlock.Math -> MathBlock(b.tex, b.source, size = size, color = color)
            is MdBlock.Bullet -> Row(Modifier.padding(start = (b.depth * 14).dp)) {
                // The marker sits on the first line's baseline: a formula there may make the line taller.
                Text(b.marker, style = body.copy(color = c.muted, lineHeight = TextUnit.Unspecified), modifier = Modifier.width(if (b.marker == "•") 16.dp else 24.dp).alignByBaseline())
                MathText(b.text, style = body, modifier = Modifier.alignByBaseline(), inline = read)
            }
            is MdBlock.Code ->
                if (MarkdownParser.firstWord(b.lang) == "trek-viz") VizFence(b.text, b.closed, live) else CodeBlock(b.lang, b.text, size)
            is MdBlock.Table -> MdTable(b, size, color, code, link)
            is MdBlock.Quote -> Row(Modifier.height(IntrinsicSize.Min)) {
                Box(Modifier.width(3.dp).fillMaxHeight().clip(RoundedCornerShape(Trek.corner(1f))).background(c.border))
                MathText(b.text, style = body.copy(color = c.muted), modifier = Modifier.padding(start = 10.dp), inline = read)
            }
            MdBlock.Rule -> Box(Modifier.fillMaxWidth().padding(vertical = 4.dp).height(1.dp).background(c.border))
        }
    }
}

/** The tag on inline code runs: [CodeChipText] draws a chip behind each. */
const val CODE_TAG = "code"

/** The room inside each end of an inline code chip: a narrow no-break space. */
const val CHIP_ROOM = "\u202F"

/**
 * Text whose inline code sits on a chip, as on the iPhone: a rounded fill with a faint rim,
 * a little wider than the code, drawn per line when the code wraps.
 */
@Composable
fun CodeChipText(
    text: AnnotatedString,
    style: TextStyle,
    modifier: Modifier = Modifier,
    /** What stands in the text's placeholders (formulas set in the line, `math/MathViews.kt`). */
    inlineContent: Map<String, InlineTextContent> = emptyMap(),
) {
    val c = Trek.colors
    val runs = remember(text) { text.getStringAnnotations(CODE_TAG, 0, text.length).filter { it.end > it.start } }
    if (runs.isEmpty()) {
        Text(text, style = style, modifier = modifier, inlineContent = inlineContent)
        return
    }
    var layout by remember { mutableStateOf<TextLayoutResult?>(null) }
    val fill = c.text.copy(alpha = 0.06f)
    val rim = c.text.copy(alpha = 0.14f)
    Text(
        text, style = style, onTextLayout = { layout = it }, inlineContent = inlineContent,
        modifier = modifier.drawBehind {
            val l = layout ?: return@drawBehind
            val corner = CornerRadius(5.dp.toPx())
            val stroke = Stroke(0.75.dp.toPx())
            for (r in runs) {
                for (line in l.getLineForOffset(r.start)..l.getLineForOffset(r.end - 1)) {
                    val from = maxOf(r.start, l.getLineStart(line))
                    val to = minOf(r.end, l.getLineEnd(line, visibleEnd = true))
                    if (to <= from) continue
                    val left = l.getBoundingBox(from).left
                    val right = l.getBoundingBox(to - 1).right
                    val box = l.getBoundingBox(from)
                    // The glyphs' own height, not the line's: the chip hugs the code.
                    val h = (box.bottom - box.top) * 0.82f
                    val top = box.top + (box.bottom - box.top - h) / 2f
                    val at = Offset(left, top)
                    val size = Size(right - left, h)
                    drawRoundRect(fill, at, size, corner)
                    drawRoundRect(rim, at, size, corner, style = stroke)
                }
            }
        },
    )
}

/** A code block: its language and Copy on top, the code below in mono, scrolling sideways. */
@Composable
private fun CodeBlock(lang: String, text: String, size: Float) {
    val c = Trek.colors
    val clipboard = LocalClipboardManager.current
    var copied by remember { mutableStateOf(false) }
    LaunchedEffect(copied) { if (copied) { delay(1600); copied = false } }
    val shape = RoundedCornerShape(Trek.corner(12f))
    Column(Modifier.fillMaxWidth().clip(shape).background(c.surface).border(0.5.dp, c.border, shape)) {
        Row(Modifier.fillMaxWidth().heightIn(min = 30.dp).padding(start = 12.dp, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(
                MarkdownParser.codeLabel(lang), style = TrekType.mono(11.5f), color = c.muted, maxLines = 1,
                modifier = Modifier.weight(1f),
            )
            Row(
                Modifier.heightIn(min = 30.dp).clip(RoundedCornerShape(8.dp))
                    .clickable(role = Role.Button) { clipboard.setText(AnnotatedString(text)); copied = true }
                    .semantics(mergeDescendants = true) { contentDescription = if (copied) "Copied" else "Copy code" }
                    .padding(horizontal = 6.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                Icon(
                    painterResource(if (copied) R.drawable.ic_checkmark else R.drawable.ic_doc_on_doc), null,
                    tint = if (copied) c.done else c.muted, modifier = Modifier.size(sym(11f, if (copied) 1.2f else 1.26f)),
                )
                Text(if (copied) "Copied" else "Copy", style = TrekType.inter(12f, FontWeight.Medium), color = if (copied) c.done else c.muted)
            }
        }
        Box(Modifier.fillMaxWidth().height(0.5.dp).background(c.border))
        Box(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(12.dp)) {
            Text(text, style = TrekType.mono(size * 0.8f).copy(color = c.text), softWrap = false)
        }
    }
}

/** Where a table's rows and columns meet, kept by its layout for its lines. */
private class Grid {
    var x = IntArray(0)
    var y = IntArray(0)
}

/**
 * A Markdown table as the iPhone draws it: each column as wide as its widest cell up to 260dp
 * (longer cells wrap), on a soft fill with a rim, the header row shaded, scrolling sideways.
 */
@Composable
private fun MdTable(t: MdBlock.Table, size: Float, color: Color, code: SpanStyle, link: SpanStyle) {
    val c = Trek.colors
    val grid = remember(t) { Grid() }
    val shape = RoundedCornerShape(Trek.corner(12f))
    val cols = t.header.size
    val all = listOf(t.header) + t.rows
    Box(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState())) {
        Layout(
            content = {
                all.forEachIndexed { r, row ->
                    row.forEachIndexed { col, cell ->
                        Box(Modifier.padding(horizontal = 11.dp, vertical = 8.dp)) {
                            MathText(
                                cell,
                                style = TrekType.conversation(size * 0.88f, if (r == 0) FontWeight.SemiBold else FontWeight.Normal, extraLine = 2f).copy(
                                    color = color,
                                    textAlign = when (t.align[col]) {
                                        MdBlock.Align.Center -> TextAlign.Center
                                        MdBlock.Align.Trailing -> TextAlign.End
                                        MdBlock.Align.Leading -> TextAlign.Start
                                    },
                                ),
                                modifier = Modifier.fillMaxWidth(),
                                inline = { MarkdownParser.inline(it, code, link) },
                            )
                        }
                    }
                }
            },
            modifier = Modifier.padding(vertical = 1.dp).clip(shape).background(c.surface.copy(alpha = 0.6f))
                .drawBehind {
                    if (grid.y.size < 2) return@drawBehind
                    drawRect(c.text.copy(alpha = 0.045f), size = Size(this.size.width, grid.y[1].toFloat()))
                    for (r in 1 until grid.y.size - 1) {
                        val w = (if (r == 1) 0.75.dp else 0.5.dp).toPx()
                        drawRect(c.border, Offset(0f, grid.y[r] - w / 2), Size(this.size.width, w))
                    }
                    val w = 0.5.dp.toPx()
                    for (col in 1 until grid.x.size - 1) drawRect(c.border.copy(alpha = c.border.alpha * 0.8f), Offset(grid.x[col] - w / 2, 0f), Size(w, this.size.height))
                }
                .border(0.75.dp, c.border, shape),
        ) { parts, _ ->
            val cap = 260.dp.roundToPx()
            val widths = IntArray(cols) { col -> all.indices.maxOf { r -> parts[r * cols + col].maxIntrinsicWidth(Constraints.Infinity).coerceAtMost(cap) } }
            val placed = parts.mapIndexed { i, m -> m.measure(Constraints.fixedWidth(widths[i % cols])) }
            val heights = IntArray(all.size) { r -> (0 until cols).maxOf { placed[r * cols + it].height } }
            grid.x = IntArray(cols + 1).also { for (i in 0 until cols) it[i + 1] = it[i] + widths[i] }
            grid.y = IntArray(all.size + 1).also { for (i in all.indices) it[i + 1] = it[i] + heights[i] }
            layout(grid.x.last(), grid.y.last()) {
                placed.forEachIndexed { i, p -> p.place(grid.x[i % cols], grid.y[i / cols]) }
            }
        }
    }
}
