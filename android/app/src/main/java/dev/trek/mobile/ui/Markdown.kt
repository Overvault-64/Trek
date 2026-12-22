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
import dev.trek.mobile.math.MathBlock
import dev.trek.mobile.math.MathText
import dev.trek.mobile.ui.theme.TrekType
import kotlinx.coroutines.delay
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.takeOrElse
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.foundation.text.InlineTextContent
import androidx.compose.ui.layout.FirstBaseline
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.Placeholder
import androidx.compose.ui.text.PlaceholderVerticalAlign
import androidx.compose.ui.unit.Dp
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
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Constraints
import dev.trek.mobile.ui.theme.JetBrainsMono
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.viz.VizFence

/**
 * The agent's words as Trek on iPhone sets them (`MarkdownText`): plain on the ground, Inter at 16
 * with room between lines, code in JetBrains Mono on a soft chip and files in a chip of their
 * type's colour with its icon, links in ember ink, lists with their dots, numbers or task boxes,
 * quotes behind a bar, code blocks in a rimmed box with their language and a Copy button, tables,
 * pictures, maths typeset (`math/MathViews.kt`) and visualizations drawn (`viz/VizCard.kt`). Text is
 * in the look's face for the conversation, at its scale.
 */
@Composable
fun Markdown(
    text: String,
    modifier: Modifier = Modifier,
    color: Color = Color.Unspecified,
    size: Float = 16f,
    /** The answer is still being written: an open `trek-viz` block is on its way. */
    live: Boolean = false,
) {
    val blocks = remember(text) { MarkdownParser.blocks(text) }
    // The iPhone's answers are in the system's primary colour: pure black, or pure white at night.
    val ink = color.takeOrElse { if (Trek.colors.dark) Color.White else Color.Black }
    MarkdownBlocks(blocks, size, ink, 10.dp, live, modifier)
}

/** Blocks one under the other: an answer's, a list item's or a quote's. */
@Composable
private fun MarkdownBlocks(blocks: List<MdBlock>, size: Float, color: Color, spacing: Dp, live: Boolean, modifier: Modifier = Modifier) {
    Column(modifier, verticalArrangement = Arrangement.spacedBy(spacing)) {
        for (b in blocks) MarkdownBlock(b, size, color, live)
    }
}

/** One line's marks (bold, code, links), for a row that isn't a whole answer: a notice. */
@Composable
fun InlineMarkdown(text: String, style: TextStyle, color: Color, modifier: Modifier = Modifier) {
    val c = Trek.colors
    val size = style.fontSize.value
    val code = SpanStyle(fontFamily = JetBrainsMono, fontWeight = FontWeight.Medium, fontSize = (size * 0.86f).sp)
    val link = SpanStyle(color = c.link)
    val dark = c.dark
    val ink: (String) -> Color = remember(dark, c.text) { { path: String -> FileTint.of(path, dark, c.text).ink } }
    val marked = remember(text, size, dark) { MarkdownParser.inline(text, code, link, ink) }
    CodeChipText(marked, style = style.copy(color = color), modifier = modifier)
}

@Composable
private fun MarkdownBlock(b: MdBlock, size: Float, color: Color, live: Boolean) {
    val c = Trek.colors
    val code = SpanStyle(fontFamily = JetBrainsMono, fontWeight = FontWeight.Medium, fontSize = (size * 0.86f * TrekType.look.conversationScale.toFloat()).sp)
    val link = SpanStyle(color = c.link)
    val dark = c.dark
    val text = c.text
    val ink: (String) -> Color = remember(dark, text) { { path: String -> FileTint.of(path, dark, text).ink } }
    val read: (String) -> AnnotatedString = { MarkdownParser.inline(it, code, link, ink) }
    val body = TrekType.conversation(size, extraLine = 3f).copy(color = color)
    when (b) {
        is MdBlock.Heading -> MathText(
            b.text,
            style = TrekType.conversation(if (b.level <= 1) size * 1.3f else size * 1.12f, FontWeight.SemiBold).copy(color = color),
            modifier = Modifier.padding(top = 4.dp).semantics { heading() },
            inline = read,
        )
        is MdBlock.Paragraph -> MathText(b.text, style = body, inline = read)
        is MdBlock.Math -> MathBlock(b.tex, b.source, size = size, color = color)
        is MdBlock.Listed -> MarkdownList(b.list, size, color, live)
        is MdBlock.Code ->
            if (MarkdownParser.firstWord(b.lang) == "trek-viz") VizFence(b.text, b.closed, live) else CodeBlock(b.lang, b.text, size)
        is MdBlock.Table -> MdTable(b, size, color, read)
        is MdBlock.Quote -> {
            val bar = c.border
            val corner = Trek.corner(1f)
            MarkdownBlocks(
                b.blocks, size, c.muted, 8.dp, live,
                Modifier.fillMaxWidth()
                    .drawBehind { drawRoundRect(bar, size = Size(3.dp.toPx(), this.size.height), cornerRadius = CornerRadius(corner.toPx())) }
                    .padding(start = 13.dp),
            )
        }
        is MdBlock.Images -> AnswerImages(b.pictures)
        is MdBlock.Video -> AnswerVideo(b.link)
        MdBlock.Rule -> Box(Modifier.fillMaxWidth().padding(vertical = 4.dp).height(1.dp).background(c.border))
    }
}

/**
 * A list: each item's marker (a dot, its number, or a task's box) on the first line of what the
 * item holds, which may be more lists, code or pictures. Tighter between items than between
 * blocks, unless it was written loose.
 */
@Composable
private fun MarkdownList(list: MdList, size: Float, color: Color, live: Boolean) {
    val c = Trek.colors
    val density = LocalDensity.current
    Column(verticalArrangement = Arrangement.spacedBy(if (list.loose) 10.dp else 6.dp)) {
        list.items.forEachIndexed { i, item ->
            Row(horizontalArrangement = Arrangement.spacedBy(if (list.ordered && item.task == null) 8.dp else 9.dp)) {
                val done = item.task
                when {
                    // Read-only: an answer's boxes say what's done, they don't take taps.
                    done != null -> Icon(
                        painterResource(if (done) R.drawable.ic_checkmark_square_fill else R.drawable.ic_square),
                        contentDescription = if (done) "done" else "to do", tint = if (done) c.done else c.muted,
                        modifier = Modifier.size(sym(size * 0.95f)).alignBy { (it.measuredHeight * 0.84f).toInt() },
                    )
                    list.ordered -> Text(
                        "${list.start + i}.", style = TrekType.conversation(size).copy(fontFeatureSettings = TrekType.tabular), color = c.muted,
                        modifier = Modifier.alignByBaseline(),
                    )
                    else -> {
                        val lift = with(density) { 4.dp.roundToPx() }
                        Box(Modifier.size(4.5.dp).alignBy { it.measuredHeight + lift }.clip(CircleShape).background(c.muted.copy(alpha = 0.8f)))
                    }
                }
                MarkdownBlocks(item.blocks, size, color, 8.dp, live, Modifier.weight(1f).alignBy(FirstBaseline))
            }
        }
    }
}

/**
 * Text whose inline code sits on a chip, as on the iPhone: a rounded fill with a faint rim, a
 * little wider than the code, drawn per line when the code wraps. A file's chip ([FILE_TAG]) has
 * its icon before its name, on a wash of its type's colour.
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
    val runs = remember(text) {
        (text.getStringAnnotations(CODE_TAG, 0, text.length) + text.getStringAnnotations(FILE_TAG, 0, text.length)).filter { it.end > it.start }
    }
    if (runs.isEmpty()) {
        Text(text, style = style, modifier = modifier, inlineContent = inlineContent)
        return
    }
    val density = LocalDensity.current
    // The icon: 0.84 of the text, as the iPhone sets it.
    val fontSize = if (style.fontSize.isSp) style.fontSize.value else 16f
    val badge = kotlin.math.round(fontSize * 0.84f)
    val icons = remember(text, badge) {
        text.getStringAnnotations(FILE_TAG, 0, text.length).map { it.item }.distinct().associate { path ->
            (BADGE_PREFIX + path) to InlineTextContent(Placeholder(badge.sp, badge.sp, PlaceholderVerticalAlign.TextCenter)) {
                FileBadge(path, with(density) { badge.sp.toDp() })
            }
        }
    }
    var layout by remember { mutableStateOf<TextLayoutResult?>(null) }
    val neutral = FileTint.neutral(c.text)
    val tints = remember(runs, c.dark, c.text) { runs.map { if (it.tag == FILE_TAG) FileTint.of(it.item, c.dark, c.text) else neutral } }
    Text(
        text, style = style, onTextLayout = { layout = it }, inlineContent = if (inlineContent.isEmpty()) icons else icons + inlineContent,
        modifier = modifier.drawBehind {
            val l = layout ?: return@drawBehind
            val corner = CornerRadius(5.dp.toPx())
            val stroke = Stroke(0.75.dp.toPx())
            runs.forEachIndexed { n, r ->
                val tint = tints[n]
                for (line in l.getLineForOffset(r.start)..l.getLineForOffset(r.end - 1)) {
                    val from = maxOf(r.start, l.getLineStart(line))
                    val to = minOf(r.end, l.getLineEnd(line, visibleEnd = true))
                    if (to <= from) continue
                    val left = l.getBoundingBox(from).left
                    val right = l.getBoundingBox(to - 1).right
                    // The code's own glyphs set the height, not the line's or an icon's: the chip hugs the code.
                    val box = l.getBoundingBox(if (text[from] == '\uFFFD' && from + 1 < to) from + 1 else from)
                    val h = (box.bottom - box.top) * 0.82f
                    val top = box.top + (box.bottom - box.top - h) / 2f
                    val at = Offset(left, top)
                    val size = Size(right - left, h)
                    drawRoundRect(tint.fill, at, size, corner)
                    drawRoundRect(tint.edge, at, size, corner, style = stroke)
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
        SidewaysScroll(Modifier.fillMaxWidth()) {
            Text(text, style = TrekType.mono(size * 0.8f).copy(color = c.text), softWrap = false, modifier = Modifier.padding(12.dp))
        }
    }
}

/**
 * What runs wider than the column and scrolls sideways (code, tables), fading out over 28dp at
 * whichever edge has more, as the iPhone's `SidewaysScroll`: cut off clean at the edge, a line
 * looked like the end of it. The fade takes the content away, so what's behind shows through.
 */
@Composable
private fun SidewaysScroll(modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    val scroll = rememberScrollState()
    Box(
        modifier
            .graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }
            .drawWithContent {
                drawContent()
                val w = 28.dp.toPx()
                // A point's slack: a width that just fits isn't "more".
                val slack = 1.dp.toPx()
                if (scroll.value > slack) drawRect(
                    Brush.horizontalGradient(listOf(Color.Transparent, Color.Black), 0f, w),
                    size = Size(w, size.height), blendMode = BlendMode.DstIn,
                )
                if (scroll.maxValue - scroll.value > slack) drawRect(
                    Brush.horizontalGradient(listOf(Color.Black, Color.Transparent), size.width - w, size.width),
                    topLeft = Offset(size.width - w, 0f), size = Size(w, size.height), blendMode = BlendMode.DstIn,
                )
            }
            .horizontalScroll(scroll),
    ) { content() }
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
private fun MdTable(t: MdBlock.Table, size: Float, color: Color, read: (String) -> AnnotatedString) {
    val c = Trek.colors
    val grid = remember(t) { Grid() }
    val shape = RoundedCornerShape(Trek.corner(12f))
    val cols = t.header.size
    val all = listOf(t.header) + t.rows
    SidewaysScroll(Modifier.fillMaxWidth()) {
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
                                inline = read,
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
