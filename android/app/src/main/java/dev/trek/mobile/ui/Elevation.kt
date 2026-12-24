package dev.trek.mobile.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.dp
import dev.trek.mobile.proto.ElevationProfile
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import kotlin.math.ceil
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

/** Where "now" is across the range, 0 to 1; no profile: the middle of an empty trail. */
internal fun nowFraction(p: ElevationProfile?): Float = when {
    p == null -> 0.5f
    p.now_at != null -> p.now_at.toFloat().coerceIn(0f, 1f)
    p.now != null && p.buckets.isNotEmpty() -> (p.now + 0.5f) / p.buckets.size
    else -> 1f
}

/**
 * Basecamp's elevation profile, as the computer draws it: the climb so far as a mountain with its
 * ridge, the summit flagged in the ink, the hiker standing at "now", and the trail ahead in dots.
 * Touch it to read a stretch. [progress] 0 to 1 is how far the mountain has risen.
 */
@Composable
internal fun ElevationChart(profile: ElevationProfile?, modifier: Modifier = Modifier, progress: Float = 1f, picked: Int? = null, onPick: (Int?) -> Unit = {}) {
    val c = Trek.colors
    val view = LocalView.current
    val measurer = rememberTextMeasurer()
    val words = TrekType.inter(11f)
    val n = profile?.buckets?.size ?: 0
    val now by rememberUpdatedState(picked)
    val pick by rememberUpdatedState(onPick)
    Canvas(
        modifier.pointerInput(n) {
            if (n > 0) awaitEachGesture {
                fun read(x: Float) {
                    val i = barAt(x, size.width.toFloat(), n)
                    if (now != i) {
                        Haptics.tick(view)
                        pick(i)
                    }
                }
                val down = awaitFirstDown(requireUnconsumed = false)
                read(down.position.x)
                // Until the finger lifts, or the page takes it to scroll.
                while (true) {
                    val at = awaitPointerEvent().changes.firstOrNull { it.id == down.id } ?: break
                    if (!at.pressed || at.isConsumed) break
                    read(at.position.x)
                }
                pick(null)
            }
        }.semantics {
            contentDescription = profile?.line?.ifEmpty { null } ?: "No activity yet"
            stateDescription = profile?.total.orEmpty()
        },
    ) {
        val top = 26.dp.toPx()
        val height = max(size.height - top - 20.dp.toPx(), 8.dp.toPx())
        val base = top + height
        val one = 1.dp.toPx()
        val ink = c.text
        val most = profile?.buckets?.maxOfOrNull { it.value } ?: 0.0
        val heights = profile?.buckets.orEmpty().map { if (most > 0) (it.value / most).toFloat() * progress else 0f }
        val fraction = nowFraction(profile)
        val nowX = fraction * size.width
        fun x(i: Int) = (i + 0.5f) / max(n, 1) * size.width
        fun y(h: Float) = base - h * (height - 2 * one)

        // The climb so far: every stretch whose middle is behind us, then where we stand now.
        val points = buildList {
            add(Offset(0f, base))
            if (n > 0) {
                val current = min((fraction * n).toInt(), n - 1)
                for (i in 0 until current) add(Offset(x(i), y(heights[i])))
                add(Offset(nowX, y(heights[current])))
            } else add(Offset(nowX, base))
        }
        val ground = points.last().y

        // Catmull-Rom through the points, as cubic Béziers, kept from dipping below the ground.
        fun Path.climb() {
            moveTo(0f, base)
            for (k in 0 until points.size - 1) {
                val p0 = points[max(k - 1, 0)]
                val p1 = points[k]
                val p2 = points[k + 1]
                val p3 = points[min(k + 2, points.size - 1)]
                cubicTo(
                    p1.x + (p2.x - p0.x) / 6, min(p1.y + (p2.y - p0.y) / 6, base),
                    p2.x - (p3.x - p1.x) / 6, min(p2.y - (p3.y - p1.y) / 6, base), p2.x, p2.y,
                )
            }
        }
        if (points.any { it.y < base - 0.5f * one }) {
            val land = Path().apply { climb(); lineTo(nowX, base); close() }
            drawPath(land, Brush.verticalGradient(listOf(ink.copy(alpha = 0.2f), ink.copy(alpha = 0.02f)), top, base))
            drawPath(Path().apply { climb() }, ink.copy(alpha = 0.45f), style = Stroke(1.5f * one, cap = StrokeCap.Round, join = StrokeJoin.Round))
        }

        // The ground walked, and the trail ahead in dots.
        drawRect(ink.copy(alpha = 0.18f), Offset(0f, base), Size(nowX, one))
        var dot = nowX + 10 * one
        while (dot < size.width - 2 * one) {
            drawRoundRect(ink.copy(alpha = 0.18f), Offset(dot, base - 0.5f * one), Size(2 * one, 2 * one), CornerRadius(one))
            dot += 7 * one
        }

        // The stretch being read.
        if (picked != null && picked < n) {
            val at = x(picked)
            drawRect(ink.copy(alpha = 0.22f), Offset(at - 0.5f * one, top - 4 * one), Size(one, base - top + 4 * one))
            if (at <= nowX + one) drawCircle(ink.copy(alpha = 0.85f), 3.5f * one, Offset(at, y(heights[picked])))
        }

        // The summit flag: a pole and a pennant in the ink (ember is for what needs you).
        profile?.summit?.takeIf { it in 0 until n && heights[it] > 0 }?.let { i ->
            val fx = min(x(i), nowX)
            val fy = y(heights[i])
            drawRect(ink.copy(alpha = 0.45f), Offset(fx - 0.5f * one, fy - 20 * one), Size(one, 20 * one))
            drawPath(
                Path().apply {
                    moveTo(fx + 0.5f * one, fy - 20 * one)
                    lineTo(fx + 12 * one, fy - 16 * one)
                    lineTo(fx + 0.5f * one, fy - 12 * one)
                    close()
                },
                ink,
            )
        }

        // The hiker, where the day stands: its pixels on whole device pixels.
        val cell = ceil(1.25f * density)
        val wide = HikerSprite.WIDTH * cell
        val left = ((nowX - wide / 2).coerceIn(0f, max(size.width - wide, 0f)) / cell).roundToInt() * cell
        val head = (ground + one).roundToInt() - HikerSprite.HEIGHT * cell
        for ((cx, cy, color) in (if (c.dark) HikerSprite.darkCells else HikerSprite.lightCells)[0]) {
            drawRect(color, Offset(left + cx * cell, head + cy * cell), Size(cell, cell))
        }

        for (tick in profile?.ticks.orEmpty()) {
            val label = measurer.measure(tick.label, words, maxLines = 1)
            val w = label.size.width.toFloat()
            val at = min(max(tick.at.toFloat() * size.width, w / 2), size.width - w / 2)
            drawText(label, c.muted, Offset(at - w / 2, base + 5 * one))
        }
    }
}

/** The tokens tile's line: tokens used so far through the range, rising left to right. */
@Composable
internal fun Sparkline(points: List<Double>, modifier: Modifier = Modifier) {
    val ink = Trek.colors.text
    Canvas(modifier.clearAndSetSemantics {}) {
        if (points.size < 2) return@Canvas
        val one = 1.dp.toPx()
        val step = size.width / (points.size - 1)
        fun Path.rise() = points.forEachIndexed { i, v ->
            val y = size.height - one - v.toFloat().coerceIn(0f, 1f) * (size.height - 2 * one)
            if (i == 0) moveTo(0f, y) else lineTo(i * step, y)
        }
        drawPath(
            Path().apply { rise(); lineTo(size.width, size.height); lineTo(0f, size.height); close() },
            Brush.verticalGradient(listOf(ink.copy(alpha = 0.14f), ink.copy(alpha = 0f))),
        )
        drawPath(Path().apply { rise() }, ink.copy(alpha = 0.6f), style = Stroke(1.5f * one, cap = StrokeCap.Round, join = StrokeJoin.Round))
    }
}
