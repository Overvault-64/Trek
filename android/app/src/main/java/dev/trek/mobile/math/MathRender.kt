package dev.trek.mobile.math

import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Typeface
import androidx.core.content.res.ResourcesCompat
import dev.trek.mobile.R
import kotlin.math.ceil
import kotlin.math.max
import kotlin.math.round

/**
 * The KaTeX faces (res/font, copied by tools/math-assets.py; SIL Open Font License), and their
 * widths for [MathLayout].
 */
class MathFonts private constructor(private val context: Context) {
    private val faces = HashMap<MathFace, Typeface>()
    private val measuring = paint()

    fun typeface(face: MathFace): Typeface = synchronized(faces) {
        faces.getOrPut(face) { ResourcesCompat.getFont(context, resource(face)) ?: Typeface.SERIF }
    }

    /** The width of [text] in [face], in ems. */
    fun width(text: String, face: MathFace): Double? {
        val w = synchronized(measuring) {
            measuring.typeface = typeface(face)
            measuring.textSize = 100f
            measuring.measureText(text)
        }
        return if (w.isFinite()) w / 100.0 else null
    }

    companion object {
        /** A paint that sets glyphs at exactly the size asked, between pixels as well. */
        fun paint(): Paint = Paint(Paint.ANTI_ALIAS_FLAG or Paint.SUBPIXEL_TEXT_FLAG or Paint.LINEAR_TEXT_FLAG).apply {
            hinting = Paint.HINTING_OFF
        }

        private fun resource(face: MathFace): Int = when (face) {
            MathFace.Main -> R.font.katex_main_regular
            MathFace.MainBold -> R.font.katex_main_bold
            MathFace.MainItalic -> R.font.katex_main_italic
            MathFace.MainBoldItalic -> R.font.katex_main_bolditalic
            MathFace.MathItalic -> R.font.katex_math_italic
            MathFace.MathBoldItalic -> R.font.katex_math_bolditalic
            MathFace.Ams -> R.font.trekmath_ams_regular
            MathFace.Caligraphic -> R.font.trekmath_caligraphic_regular
            MathFace.Fraktur -> R.font.katex_fraktur_regular
            MathFace.Script -> R.font.trekmath_script_regular
            MathFace.SansSerif -> R.font.katex_sansserif_regular
            MathFace.Typewriter -> R.font.katex_typewriter_regular
            MathFace.Size1 -> R.font.trekmath_size1_regular
            MathFace.Size2 -> R.font.trekmath_size2_regular
            MathFace.Size3 -> R.font.trekmath_size3_regular
            MathFace.Size4 -> R.font.trekmath_size4_regular
        }

        @Volatile
        private var shared: MathFonts? = null

        fun get(context: Context): MathFonts =
            shared?.takeIf { it.context === context.applicationContext }
                ?: MathFonts(context.applicationContext).also { shared = it }
    }
}

/**
 * A formula typeset and sized in pixels, ready to draw in any colour: how wide and tall it is, with
 * a little room for ink past its box (an italic letter's tail, a hat), and how far down its
 * baseline sits.
 */
class MathDrawn(
    val box: MathBox,
    /** Pixels per em. */
    val em: Float,
    val padX: Float,
    val padY: Float,
    val width: Float,
    val height: Float,
    val baseline: Float,
) {
    /** Paint the formula with its top left corner at the canvas's origin. */
    fun draw(canvas: Canvas, fonts: MathFonts, color: Int) {
        val paint = MathFonts.paint()
        paint.color = color
        fun px(x: Double) = (padX + x * em).toFloat()
        fun py(y: Double) = (baseline - y * em).toFloat()
        // A rule at least a pixel thick, on whole pixels: crisp, never blurred away.
        fun rule(x: Double, y: Double, w: Double, h: Double) {
            paint.style = Paint.Style.FILL
            val thick = max(round(h * em).toFloat(), 1f)
            val top = round(py(y + h))
            canvas.drawRect(px(x), top, px(x) + (w * em).toFloat(), top + thick, paint)
        }
        for (item in box.items) {
            when (item) {
                is MathItem.Glyph -> {
                    paint.style = Paint.Style.FILL
                    paint.typeface = fonts.typeface(item.face)
                    paint.textSize = (item.size * em).toFloat()
                    canvas.drawText(item.text, px(item.x), py(item.y), paint)
                }
                is MathItem.Rule -> rule(item.x, item.y, item.w, item.h)
                is MathItem.Frame -> {
                    rule(item.x, item.y, item.w, item.t)
                    rule(item.x, item.y + item.h - item.t, item.w, item.t)
                    val side = max(round(item.t * em).toFloat(), 1f)
                    paint.style = Paint.Style.FILL
                    val top = py(item.y + item.h)
                    val bottom = top + (item.h * em).toFloat()
                    canvas.drawRect(px(item.x), top, px(item.x) + side, bottom, paint)
                    canvas.drawRect(px(item.x + item.w) - side, top, px(item.x + item.w), bottom, paint)
                }
                is MathItem.Strike -> {
                    paint.style = Paint.Style.STROKE
                    paint.strokeWidth = max((item.t * em).toFloat(), 1f)
                    paint.strokeCap = Paint.Cap.ROUND
                    val from = if (item.forward) py(item.y) else py(item.y + item.h)
                    val to = if (item.forward) py(item.y + item.h) else py(item.y)
                    canvas.drawLine(px(item.x), from, px(item.x + item.w), to, paint)
                }
            }
        }
    }
}

/**
 * Formulas typeset by [MathLayout], set this much larger than the text around them. A formula with
 * a command Trek doesn't know isn't typeset at all (null), so its source shows instead of a guess.
 */
object MathRender {
    /** KaTeX's x-height is Computer Modern's, well below Inter's (the desktop's `SCALE`). */
    const val SCALE = 1.21f

    private const val LIMIT = 600

    /** By style, size and TeX; null for a formula known not to draw. */
    private val cache = object : LinkedHashMap<String, MathDrawn?>(64, 0.75f, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, MathDrawn?>) = size > LIMIT
    }

    /** [tex] at [em] pixels per em: display maths, or inline. Null when it can't be. */
    fun typeset(tex: String, display: Boolean, em: Float, point: Float = 1f, measure: (String, MathFace) -> Double?): MathDrawn? {
        val key = "${if (display) "D" else "T"}$em/$point|$tex"
        synchronized(cache) { if (cache.containsKey(key)) return cache[key] }
        val drawn = make(tex, display, em, point, measure)
        synchronized(cache) { cache[key] = drawn }
        return drawn
    }

    private fun make(tex: String, display: Boolean, em: Float, point: Float, measure: (String, MathFace) -> Double?): MathDrawn? {
        if (tex.length > 20_000) return null
        val nodes = MathParse.parse(tex)
        if (nodes.isEmpty() || MathParse.hasUnknown(nodes)) return null
        val box = MathLayout.typeset(nodes, display, measure)
        // Past what a view can be measured at, a formula shows its source.
        if (!(box.w > 0 && box.h + box.d > 0 && box.w * em < 8000 && (box.h + box.d) * em < 30_000)) return null
        // Less room in a line of text, where it would read as space.
        // Rounded up to whole points, as the iPhone's picture of a formula is.
        fun whole(pixels: Double) = (ceil(pixels / point) * point).toFloat()
        val padX = whole(em * if (display) 0.1 else 0.03)
        val padY = whole(em * if (display) 0.15 else 0.04)
        return MathDrawn(
            box = box, em = em, padX = padX, padY = padY,
            width = whole(box.w * em) + 2 * padX,
            height = whole((box.h + box.d) * em) + 2 * padY,
            baseline = padY + (box.h * em).toFloat(),
        )
    }
}
