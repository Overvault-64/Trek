package dev.trek.mobile.math

import kotlin.math.roundToInt
import androidx.compose.ui.layout.layout
import android.graphics.Paint
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.InlineTextContent
import androidx.compose.foundation.text.appendInlineContent
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.takeOrElse
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.Placeholder
import androidx.compose.ui.text.PlaceholderVerticalAlign
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import androidx.core.content.res.ResourcesCompat
import dev.trek.mobile.R
import dev.trek.mobile.ui.CHIP_ROOM
import dev.trek.mobile.ui.CODE_TAG
import dev.trek.mobile.ui.CodeChipText
import dev.trek.mobile.ui.theme.JetBrainsMono
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import kotlin.math.max

/*
 * Maths in an answer, as Trek on iPhone sets it (MathText.swift). Two ways in:
 *
 * - `MathBlock(tex, source)`: a formula of its own, for a display region (`MathDetect.splitDisplay`
 *   finds them in a paragraph; `MathDetect.joinLines` keeps a formula over several lines whole).
 * - `MathText(markdown, style, inline = …)`: a paragraph, heading, list item or cell with formulas
 *   in its lines. `inline` is whatever reads the Markdown (bold, links, code). Text with no maths
 *   comes out exactly as that reader set it.
 */

/** A formula drawn in [color], at its own size. */
@Composable
private fun MathCanvas(drawn: MathDrawn, color: Color, modifier: Modifier = Modifier) {
    val fonts = MathFonts.get(LocalContext.current)
    Canvas(modifier) { drawIntoCanvas { drawn.draw(it.nativeCanvas, fonts, color.toArgb()) } }
}

/**
 * Display maths: a formula of its own, centred, scrolling sideways when it's wider than the column.
 * One Trek can't draw shows its [source] (the formula as written, delimiters and all), as code.
 */
@Composable
fun MathBlock(tex: String, source: String, modifier: Modifier = Modifier, size: Float = 16f, color: Color = Color.Unspecified) {
    val c = Trek.colors
    val density = LocalDensity.current
    val fonts = MathFonts.get(LocalContext.current)
    val em = with(density) { (TrekType.fit(size) * MathRender.SCALE).toPx() }
    val point = LocalDensity.current.density
    val drawn = remember(tex, em, fonts, point) { MathRender.typeset(tex, true, em, point, fonts::width) }
    val scroll = rememberScrollState()
    if (drawn != null) {
        Box(
            modifier.fillMaxWidth().padding(vertical = 2.dp).horizontalScroll(scroll).semantics { contentDescription = tex.trim() },
            contentAlignment = Alignment.Center,
        ) {
            MathCanvas(drawn, color.takeOrElse { c.text }, Modifier.size(with(density) { drawn.width.toDp() }, with(density) { drawn.height.toDp() }))
        }
    } else {
        val shape = RoundedCornerShape(12.dp)
        Box(modifier.fillMaxWidth().clip(shape).background(c.surface).border(0.5.dp, c.border, shape).horizontalScroll(scroll)) {
            Text(source, style = TrekType.mono(size * 0.8f).copy(color = c.text), softWrap = false, modifier = Modifier.padding(12.dp))
        }
    }
}

/** A paragraph's text with its formulas set in the line. */
private class MathInline(
    val text: AnnotatedString,
    /** The formulas, for `Text(inlineContent = …)`. */
    val formulas: Map<String, InlineTextContent>,
    /** The style to set [text] in. */
    val style: TextStyle,
    /** Pixels the text is drawn higher by, and takes less of the height, at its two ends. */
    val above: Float = 0f,
    val below: Float = 0f,
)

/** What stands in for the nth formula while Markdown reads the text: supplementary private use. */
private const val PLACEHOLDER = 0xF0000

/**
 * [markdown] with each formula masked by a placeholder, read by [inline] as usual, and the
 * placeholders then replaced by the formulas (`$…$`, `\(…\)`, and `$$…$$` or `\[…\]` where a
 * block can't go). One Trek can't draw shows its source in a code chip, and one still being written
 * shows as written until it closes.
 */
@Composable
private fun rememberMathInline(markdown: String, style: TextStyle, inline: (String) -> AnnotatedString, color: Color = Color.Unspecified): MathInline {
    val density = LocalDensity.current
    val context = LocalContext.current
    val fonts = MathFonts.get(context)
    val textColor = color.takeOrElse { style.color.takeOrElse { Trek.colors.text } }
    val textPx = with(density) { style.fontSize.toPx() }
    val em = textPx * MathRender.SCALE

    // The text's own reach above and below its baseline, and how wide its space is (in ems).
    val (ascent, descent, space) = remember(textPx) {
        val paint = Paint().apply {
            typeface = ResourcesCompat.getFont(context, R.font.inter_regular)
            textSize = textPx
        }
        Triple(-paint.fontMetrics.ascent, paint.fontMetrics.descent, paint.measureText(" ") / textPx)
    }
    val line = if (style.lineHeight.isSp) with(density) { style.lineHeight.toPx() } else 0f
    // How much larger than the text a space has to be to hold a line at the style's height.
    val stretch = max(1f, line / (ascent + descent))

    val b = remember(markdown) { markdown.encodeToByteArray() }
    val regions = remember(markdown) { MathDetect.regions(b) }
    val read = if (regions.isEmpty()) {
        inline(markdown)
    } else {
        val masked = StringBuilder()
        var at = 0
        for ((n, r) in regions.withIndex()) {
            masked.append(b.decodeToString(at, r.start)).appendCodePoint(PLACEHOLDER + n)
            at = r.end
        }
        masked.append(b.decodeToString(at, b.size))
        inline(masked.toString())
    }
    if (regions.isEmpty()) return MathInline(read, emptyMap(), style)

    val plain = Trek.colors.text
    // A placeholder's size converts back to pixels in a straight line, whatever the font scale.
    fun asSp(px: Float) = (px / (density.density * density.fontScale)).sp
    val formulas = HashMap<String, InlineTextContent>()
    // Where the formulas stand in the text: their own source, which no other style may split.
    val stands = mutableListOf<IntRange>()
    val text = buildAnnotatedString {
        var start = 0
        var i = 0
        val s = read.text
        while (i < s.length) {
            val cp = s.codePointAt(i)
            val next = i + Character.charCount(cp)
            val n = cp - PLACEHOLDER
            if (n in regions.indices) {
                if (start < i) append(read.subSequence(start, i))
                val region = regions[n]
                val source = region.source(b)
                if (!region.closed) {
                    append(source)
                } else {
                    val drawn = MathRender.typeset(region.tex(b), false, em, density.density, fonts::width)
                    if (drawn == null) {
                        sourceChip(source, style.fontSize, plain)
                    } else {
                        // As iOS sets a formula in a line: the line reaches the formula's whole
                        // height above the baseline, and its depth further below than text does.
                        // One placeholder can only grow one side, so a second, empty one grows
                        // the other; a word joiner keeps it on the formula's line.
                        val id = "math$n"
                        val from = length
                        appendInlineContent(id, source)
                        appendInlineContent("$id-depth", "\u2060")
                        stands += from until length
                        val depth = drawn.height - drawn.baseline
                        // Every line carries the line spacing above it (see the end of this function).
                        val height = max(ascent, drawn.height) + ascent * (stretch - 1)
                        val top = height - drawn.baseline
                        formulas["$id-depth"] = InlineTextContent(
                            Placeholder(
                                width = 0.sp,
                                height = asSp(ascent + descent * stretch + depth),
                                placeholderVerticalAlign = PlaceholderVerticalAlign.TextTop,
                            ),
                        ) {}
                        formulas[id] = InlineTextContent(
                            Placeholder(
                                width = asSp(drawn.width),
                                height = asSp(height),
                                placeholderVerticalAlign = PlaceholderVerticalAlign.AboveBaseline,
                            ),
                        ) {
                            val tex = region.tex(b).trim()
                            val canvasFonts = MathFonts.get(LocalContext.current)
                            Canvas(Modifier.fillMaxSize().semantics { contentDescription = tex }) {
                                drawIntoCanvas {
                                    val canvas = it.nativeCanvas
                                    canvas.save()
                                    canvas.translate(0f, top)
                                    drawn.draw(canvas, canvasFonts, textColor.toArgb())
                                    canvas.restore()
                                }
                            }
                        }
                    }
                }
                start = next
            }
            i = next
        }
        if (start < s.length) append(read.subSequence(start, s.length))
    }
    if (formulas.isEmpty()) return MathInline(text, formulas, style)

    // Compose takes a fixed line height's measure from the first line and gives it to every
    // other, so a tall formula further down would overlap the line above it. So no line height
    // here: each line is as tall as what's on it, and its spaces, set larger but no wider,
    // hold it to at least the style's.
    val tall = style.fontSize * stretch
    val held = SpanStyle(fontSize = tall, letterSpacing = (space * (style.fontSize.value / tall.value - 1)).em)
    val chips = text.getStringAnnotations(CODE_TAG, 0, text.length)
    val spaced = buildAnnotatedString {
        append(text)
        // A last line of one word has no space: an unbreakable one of no width stands in.
        append('\u2060')
        for (i in 0..text.length) {
            if (i == text.length || (text[i] == ' ' && stands.none { i in it } && chips.none { i >= it.start && i < it.end })) {
                addStyle(held, i, i + 1)
            }
        }
    }
    // The spaces put the line spacing above and below every line; the iPhone puts it only between
    // lines, under the formulas' own reach. So each formula reaches as much higher, and the
    // paragraph gives back what its two ends have too much of.
    return MathInline(spaced, formulas, style.copy(lineHeight = TextUnit.Unspecified), ascent * (stretch - 1), descent * (stretch - 1))
}

/** Draws [above] pixels higher and takes that much, and [below] at the foot, off the height. */
private fun Modifier.trimmed(above: Float, below: Float): Modifier =
    if (above <= 0f && below <= 0f) this else layout { measurable, constraints ->
        val placed = measurable.measure(constraints)
        val up = above.roundToInt()
        layout(placed.width, max(placed.height - up - below.roundToInt(), 0)) { placed.place(0, -up) }
    }

/**
 * A formula Trek can't draw: its TeX in a quiet code chip, as `code` in an answer looks. Word
 * joiners inside the delimiters keep a line from breaking next to them.
 */
private fun AnnotatedString.Builder.sourceChip(source: String, size: TextUnit, color: Color) {
    val open = if (source.startsWith("$$")) 2 else if (source.startsWith("$")) 1 else 2
    val close = if (source.endsWith("$$")) 2 else if (source.endsWith("$")) 1 else 2
    val joined = if (source.length > open + close) {
        source.take(open) + "\u2060" + source.substring(open, source.length - close) + "\u2060" + source.takeLast(close)
    } else {
        source
    }
    pushStringAnnotation(CODE_TAG, "")
    withStyle(
        SpanStyle(fontFamily = JetBrainsMono, fontWeight = FontWeight.Medium, fontSize = size * 0.86f, color = color.copy(alpha = 0.92f)),
    ) { append(CHIP_ROOM + joined + CHIP_ROOM) }
    pop()
}

/**
 * Inline Markdown with its formulas typeset in the line. [inline] reads the Markdown (the app's
 * own reader, so bold, links and code look as they do everywhere else).
 */
@Composable
fun MathText(markdown: String, style: TextStyle, modifier: Modifier = Modifier, inline: (String) -> AnnotatedString) {
    // Most text has no maths: nothing to find or measure.
    if ('$' !in markdown && "\\(" !in markdown && "\\[" !in markdown) {
        CodeChipText(inline(markdown), style = style, modifier = modifier)
        return
    }
    val maths = rememberMathInline(markdown, style, inline)
    CodeChipText(maths.text, style = maths.style, modifier = modifier.trimmed(maths.above, maths.below), inlineContent = maths.formulas)
}
