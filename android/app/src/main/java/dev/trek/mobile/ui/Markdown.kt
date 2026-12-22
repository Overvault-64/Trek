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
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.trek.mobile.ui.theme.JetBrainsMono
import dev.trek.mobile.ui.theme.Trek

/** Markdown's blocks, as far as answers and plans use them. */
sealed interface MdBlock {
    data class Heading(val level: Int, val text: String) : MdBlock
    data class Paragraph(val text: String) : MdBlock
    data class Bullet(val marker: String, val text: String, val depth: Int) : MdBlock
    data class Code(val lang: String, val text: String) : MdBlock
    data class Quote(val text: String) : MdBlock
    data object Rule : MdBlock
}

object MarkdownParser {
    private val heading = Regex("""^(#{1,6})\s+(.*)$""")
    private val bullet = Regex("""^(\s*)([-*+]|\d+[.)])\s+(.*)$""")

    fun blocks(src: String): List<MdBlock> {
        val out = mutableListOf<MdBlock>()
        val lines = src.replace("\r\n", "\n").split('\n')
        var i = 0
        val para = StringBuilder()
        fun flush() {
            if (para.isNotBlank()) out.add(MdBlock.Paragraph(para.toString().trim()))
            para.clear()
        }
        while (i < lines.size) {
            val line = lines[i]
            val t = line.trim()
            when {
                t.startsWith("```") -> {
                    flush()
                    val lang = t.removePrefix("```").trim()
                    val body = StringBuilder()
                    i++
                    while (i < lines.size && !lines[i].trim().startsWith("```")) {
                        if (body.isNotEmpty()) body.append('\n')
                        body.append(lines[i])
                        i++
                    }
                    out.add(MdBlock.Code(lang, body.toString()))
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
 * rimmed box with their language and a Copy button.
 */
@Composable
fun Markdown(text: String, modifier: Modifier = Modifier, color: Color = Trek.colors.text, size: Float = 16f) {
    val c = Trek.colors
    val blocks = remember(text) { MarkdownParser.blocks(text) }
    val code = SpanStyle(fontFamily = JetBrainsMono, fontWeight = FontWeight.Medium, fontSize = (size * 0.86f).sp)
    val link = SpanStyle(color = c.emberInk)
    val body = TrekType.inter(size, extraLine = 3f).copy(color = color)
    Column(modifier, verticalArrangement = Arrangement.spacedBy(10.dp)) {
        for (b in blocks) when (b) {
            is MdBlock.Heading -> CodeChipText(
                MarkdownParser.inline(b.text, code, link),
                style = TrekType.inter(if (b.level <= 2) size + 4f else size + 1f, FontWeight.SemiBold).copy(color = color),
                modifier = Modifier.semantics { heading() },
            )
            is MdBlock.Paragraph -> CodeChipText(MarkdownParser.inline(b.text, code, link), style = body)
            is MdBlock.Bullet -> Row(Modifier.padding(start = (b.depth * 14).dp)) {
                Text(b.marker, style = body.copy(color = c.muted), modifier = Modifier.width(if (b.marker == "•") 16.dp else 24.dp))
                CodeChipText(MarkdownParser.inline(b.text, code, link), style = body)
            }
            is MdBlock.Code -> CodeBlock(b.lang, b.text)
            is MdBlock.Quote -> Row(Modifier.height(IntrinsicSize.Min)) {
                Box(Modifier.width(3.dp).fillMaxHeight().clip(RoundedCornerShape(1.dp)).background(c.border))
                CodeChipText(MarkdownParser.inline(b.text, code, link), style = body.copy(color = c.muted), modifier = Modifier.padding(start = 10.dp))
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
fun CodeChipText(text: AnnotatedString, style: TextStyle, modifier: Modifier = Modifier) {
    val c = Trek.colors
    val runs = remember(text) { text.getStringAnnotations(CODE_TAG, 0, text.length).filter { it.end > it.start } }
    if (runs.isEmpty()) {
        Text(text, style = style, modifier = modifier)
        return
    }
    var layout by remember { mutableStateOf<TextLayoutResult?>(null) }
    val fill = c.text.copy(alpha = 0.06f)
    val rim = c.text.copy(alpha = 0.14f)
    Text(
        text, style = style, onTextLayout = { layout = it },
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
private fun CodeBlock(lang: String, text: String) {
    val c = Trek.colors
    val clipboard = LocalClipboardManager.current
    var copied by remember { mutableStateOf(false) }
    LaunchedEffect(copied) { if (copied) { delay(1600); copied = false } }
    val shape = RoundedCornerShape(12.dp)
    Column(Modifier.fillMaxWidth().clip(shape).background(c.surface).border(0.5.dp, c.border, shape)) {
        Row(Modifier.fillMaxWidth().heightIn(min = 30.dp).padding(start = 12.dp, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(lang.ifEmpty { "code" }, style = TrekType.mono(11.5f), color = c.muted, modifier = Modifier.weight(1f))
            Row(
                Modifier.clip(RoundedCornerShape(8.dp)).clickable(role = Role.Button) { clipboard.setText(AnnotatedString(text)); copied = true }
                    .padding(horizontal = 6.dp, vertical = 6.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                Icon(
                    painterResource(if (copied) R.drawable.lucide_check else R.drawable.lucide_copy), null,
                    tint = if (copied) c.done else c.muted, modifier = Modifier.size(12.dp),
                )
                Text(if (copied) "Copied" else "Copy", style = TrekType.inter(12f, FontWeight.Medium), color = if (copied) c.done else c.muted)
            }
        }
        Box(Modifier.fillMaxWidth().height(0.5.dp).background(c.border))
        Box(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(12.dp)) {
            Text(text, style = TrekType.mono(12.8f).copy(color = c.text), softWrap = false)
        }
    }
}
