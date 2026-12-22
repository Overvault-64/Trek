package dev.trek.mobile.math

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
import androidx.compose.ui.text.style.LineHeightStyle
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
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

/** Whether [markdown] holds a formula (closed or still being written). */
fun hasMath(markdown: String): Boolean =
    (markdown.contains('$') || markdown.contains("\\(") || markdown.contains("\\[")) && MathDetect.regions(markdown).isNotEmpty()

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
    val em = with(density) { (size * MathRender.SCALE).sp.toPx() }
    val drawn = remember(tex, em, fonts) { MathRender.typeset(tex, true, em, fonts::width) }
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
class MathInline(
    val text: AnnotatedString,
    /** The formulas, for `Text(inlineContent = …)`. */
    val formulas: Map<String, InlineTextContent>,
    /** The tallest formula's line, in pixels: taller than the text's line height, the line must grow. */
    val tallest: Float,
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
fun rememberMathInline(markdown: String, style: TextStyle, inline: (String) -> AnnotatedString, color: Color = Color.Unspecified): MathInline {
    val density = LocalDensity.current
    val context = LocalContext.current
    val fonts = MathFonts.get(context)
    val textColor = color.takeOrElse { style.color.takeOrElse { Trek.colors.text } }
    val textPx = with(density) { style.fontSize.toPx() }
    val em = textPx * MathRender.SCALE

    // How far the middle of the text's letters sits above its baseline: a placeholder centres on it.
    val middle = remember(textPx) {
        val paint = Paint().apply {
            typeface = ResourcesCompat.getFont(context, R.font.inter_regular)
            textSize = textPx
        }
        -(paint.fontMetrics.ascent + paint.fontMetrics.descent) / 2
    }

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
    if (regions.isEmpty()) return MathInline(read, emptyMap(), 0f)

    val plain = Trek.colors.text
    // A placeholder's size converts back to pixels in a straight line, whatever the font scale.
    fun asSp(px: Float) = (px / (density.density * density.fontScale)).sp
    val formulas = HashMap<String, InlineTextContent>()
    var tallest = 0f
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
                    val drawn = MathRender.typeset(region.tex(b), false, em, fonts::width)
                    if (drawn == null) {
                        sourceChip(source, style.fontSize, plain)
                    } else {
                        val id = "math$n"
                        appendInlineContent(id, source)
                        val below = drawn.height - drawn.baseline
                        val height = 2 * max(drawn.baseline - middle, below + middle)
                        tallest = max(tallest, height)
                        val top = height / 2 + middle - drawn.baseline
                        formulas[id] = InlineTextContent(
                            Placeholder(
                                width = asSp(drawn.width),
                                height = asSp(height),
                                placeholderVerticalAlign = PlaceholderVerticalAlign.TextCenter,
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
    return MathInline(text, formulas, tallest)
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
    val density = LocalDensity.current
    val line = if (style.lineHeight.isSp) with(density) { style.lineHeight.toPx() } else 0f
    // A formula taller than the line needs the line to grow around it.
    val fitted = if (maths.tallest > line) {
        style.copy(
            lineHeightStyle = LineHeightStyle(
                alignment = LineHeightStyle.Alignment.Center,
                trim = LineHeightStyle.Trim.None,
                mode = LineHeightStyle.Mode.Minimum,
            ),
        )
    } else {
        style
    }
    CodeChipText(maths.text, style = fitted, modifier = modifier, inlineContent = maths.formulas)
}
