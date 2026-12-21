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
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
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
                if (end > i) { withStyle(code) { append(text.substring(i + 1, end)) }; i = end + 1; continue }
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

@Composable
fun Markdown(text: String, modifier: Modifier = Modifier, color: Color = Trek.colors.text) {
    val c = Trek.colors
    val blocks = remember(text) { MarkdownParser.blocks(text) }
    val code = SpanStyle(fontFamily = JetBrainsMono, fontSize = 13.5.sp, background = c.text.copy(alpha = 0.07f))
    val link = SpanStyle(color = c.accent)
    val body = MaterialTheme.typography.bodyLarge.copy(color = color, lineHeight = 23.sp)
    Column(modifier, verticalArrangement = Arrangement.spacedBy(8.dp)) {
        for (b in blocks) when (b) {
            is MdBlock.Heading -> Text(
                MarkdownParser.inline(b.text, code, link),
                style = (if (b.level <= 2) MaterialTheme.typography.titleLarge else MaterialTheme.typography.titleMedium).copy(color = color),
            )
            is MdBlock.Paragraph -> Text(MarkdownParser.inline(b.text, code, link), style = body)
            is MdBlock.Bullet -> Row(Modifier.padding(start = (b.depth * 14).dp)) {
                Text(b.marker, style = body.copy(color = c.muted), modifier = Modifier.width(if (b.marker == "•") 16.dp else 24.dp))
                Text(MarkdownParser.inline(b.text, code, link), style = body)
            }
            is MdBlock.Code -> Box(
                Modifier.fillMaxWidth().clip(RoundedCornerShape(8.dp)).background(c.surface).horizontalScroll(rememberScrollState()).padding(10.dp),
            ) { Text(b.text, style = Trek.mono.copy(color = c.text)) }
            is MdBlock.Quote -> Row {
                Box(Modifier.width(3.dp).background(c.border))
                Text(MarkdownParser.inline(b.text, code, link), style = body.copy(color = c.muted), modifier = Modifier.padding(start = 10.dp))
            }
            MdBlock.Rule -> Box(Modifier.fillMaxWidth().padding(vertical = 4.dp).background(c.border).padding(top = 1.dp))
        }
    }
}
