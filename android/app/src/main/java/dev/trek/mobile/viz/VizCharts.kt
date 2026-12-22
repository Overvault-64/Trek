package dev.trek.mobile.viz

import androidx.compose.ui.unit.em
import kotlin.math.asin
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.atan2
import kotlin.math.ceil
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.sqrt

// Charts of values: bars, lines, a donut, stat tiles, tables, heatmaps and treemaps. Tapping a mark
// picks it out and reads its value (the computer's hover); tapping it again lets go. Trek on
// iPhone's VizCharts.swift, drawn here without a chart library.

@Composable
private fun Caption(text: String, look: VizLook, modifier: Modifier = Modifier, align: TextAlign? = null) {
    VizText(text, vizStyle(12f, look.muted), modifier, maxLines = 2, align = align)
}

/** An axis's name with the unit its values are in, whichever of them there is. */
private fun axisName(label: String?, unit: String?): String? {
    if (label.isNullOrEmpty()) return unit
    return if (unit == null) label else "$label ($unit)"
}

// Bar

@Composable
fun VizBars(content: VizContent.Bar, ctx: VizContext) {
    val menu = LocalVizMenu.current
    val look = ctx.look
    val bars = content.bars
    val lo = bars.fold(0.0) { a, b -> min(a, b.value) }
    val hi = bars.fold(0.0) { a, b -> max(a, b.value) }
    val scale = VizScale.nice(lo, hi, 3)
    // A short unit goes on each value, a long one once, on the axis.
    val long = (content.unit?.length ?: 0) > 5
    val texts = bars.map { VizFormat.withUnit(VizFormat.number(it.value), if (long) null else content.unit) }
    val measurer = rememberTextMeasurer(cacheSize = 128)
    val value = vizStyle(11.5f, look.fg, mono = true)
    BoxWithConstraints {
        val width = maxWidth.value
        // Room past the scale for the value written at a bar's end.
        val need = min(((texts.maxOfOrNull { it.length } ?: 0) * 7f + 10) / max(width - 130, 60f), 0.6f)
        val room = (scale.hi - scale.lo) * max(0.22, (need / (1 - need)).toDouble())
        val from = if (lo < 0) scale.lo - room else scale.lo
        val to = if (hi > 0) scale.hi + room else scale.hi
        fun at(v: Double): Float = ((v - from) / (to - from)).toFloat()
        Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            content.yLabel?.let { Caption(it, look) }
            // Labels in a column of their own, the bars on a track beside them, the scale under the
            // track: as the computer lays a bar chart out.
            VizInset(look) {
                Row {
                    Column(Modifier.width(104.dp)) {
                        bars.forEachIndexed { i, bar ->
                            VizText(
                                bar.label, vizStyle(12.5f, look.fg.copy(alpha = 0.86f * ctx.presence(i))),
                                Modifier.width(104.dp).height(30.dp).padding(end = 10.dp, top = 7.dp),
                                overflow = TextOverflow.MiddleEllipsis, onTap = { ctx.pick(i) },
                            )
                        }
                    }
                    Canvas(
                        Modifier.weight(1f).height((bars.size * 30).dp)
                            .pointerInput(ctx) { detectTapGestures(onLongPress = { menu() }) { p -> (p.y / 30.dp.toPx()).toInt().takeIf { it in bars.indices }?.let(ctx::pick) } }
                            .semantics { contentDescription = bars.indices.joinToString("; ") { "${bars[it].label} ${texts[it]}" } },
                    ) {
                        val one = 1.dp.toPx()
                        for (t in scale.ticks) {
                            drawRect(if (t == 0.0) look.hairline else look.grid, Offset(at(t) * size.width - one / 2, 0f), Size(one, size.height))
                        }
                        val zero = at(0.0) * size.width
                        bars.forEachIndexed { i, bar ->
                            val end = at(bar.value * ctx.enter) * size.width
                            val top = (i * 30 + 7.5f).dp.toPx()
                            val on = ctx.selected == i
                            val left = min(zero, end)
                            val w = abs(end - zero)
                            drawRoundRect(
                                look.tone(bar.tone).let { it.copy(alpha = it.alpha * if (on) 1f else 0.86f * ctx.presence(i)) },
                                Offset(left, top), Size(w, 15.dp.toPx()), CornerRadius(min(4.dp.toPx(), w / 2)),
                            )
                            val text = measurer.measure(
                                texts[i],
                                value.copy(color = look.fg.copy(alpha = (if (on) 1f else 0.78f * ctx.presence(i)) * ctx.enter)),
                                maxLines = 1,
                            )
                            val x = if (bar.value < 0) end - 6.dp.toPx() - text.size.width else end + 6.dp.toPx()
                            drawText(text, topLeft = Offset(x, top + 7.5f.dp.toPx() - text.size.height / 2f))
                        }
                    }
                }
                Row(Modifier.padding(top = 6.dp)) {
                    Spacer(Modifier.width(104.dp))
                    AxisLabels(scale.ticks.map(::at), 14.dp, Modifier.weight(1f)) { i ->
                        Text(VizFormat.tick(scale.ticks[i], scale.step), style = vizStyle(10.5f, look.muted, mono = true), softWrap = false)
                    }
                }
            }
            val name = if (long) axisName(content.xLabel, content.unit) else content.xLabel
            name?.let { Caption(it, look, Modifier.fillMaxWidth(), TextAlign.Center) }
        }
    }
}

// Line

private class Point(val x: Int, val y: Double, val run: Int, /** A gap on either side: there is no line to show it. */ val alone: Boolean)

/** The values there are, in their unbroken runs. */
private fun points(values: List<Double?>): List<Point> {
    var run = 0
    val out = ArrayList<Point>()
    for (i in values.indices) {
        val v = values[i]
        if (v == null) {
            run += 1
            continue
        }
        val before = i > 0 && values[i - 1] != null
        val after = i + 1 < values.size && values[i + 1] != null
        out.add(Point(i, v, run, !before && !after))
    }
    return out
}

/** A smooth curve through [p] that never overshoots a value (the monotone cubic charts use). */
private fun Path.monotone(p: List<Offset>, move: Boolean = true) {
    if (p.isEmpty()) return
    if (move) moveTo(p[0].x, p[0].y) else lineTo(p[0].x, p[0].y)
    if (p.size == 2) lineTo(p[1].x, p[1].y)
    if (p.size < 3) return
    val n = p.size
    val h = FloatArray(n - 1) { p[it + 1].x - p[it].x }
    val s = FloatArray(n - 1) { if (h[it] == 0f) 0f else (p[it + 1].y - p[it].y) / h[it] }
    val t = FloatArray(n)
    fun sign(v: Float) = if (v < 0) -1f else 1f
    for (i in 1 until n - 1) {
        val mean = (s[i - 1] * h[i] + s[i] * h[i - 1]) / (h[i - 1] + h[i]).let { if (it == 0f) 1f else it }
        t[i] = (sign(s[i - 1]) + sign(s[i])) * min(min(abs(s[i - 1]), abs(s[i])), 0.5f * abs(mean))
    }
    t[0] = (3 * s[0] - t[1]) / 2
    t[n - 1] = (3 * s[n - 2] - t[n - 2]) / 2
    for (i in 0 until n - 1) {
        val d = h[i] / 3
        cubicTo(p[i].x + d, p[i].y + d * t[i], p[i + 1].x - d, p[i + 1].y - d * t[i + 1], p[i + 1].x, p[i + 1].y)
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun VizLine(content: VizContent.Line, ctx: VizContext) {
    val menu = LocalVizMenu.current
    val look = ctx.look
    val series = content.series
    val xLabels = content.xLabels
    val n = xLabels.size
    val visible = series.indices.filter { it !in ctx.hidden }
    val all = visible.flatMap { series[it].values.filterNotNull() }
    val mn = all.minOrNull() ?: 0.0
    val mx = all.maxOrNull() ?: 1.0
    // Include zero unless the values sit far from it: a line's shape matters more than its base.
    val scale = VizScale.nice(if (mn >= 0 && mn <= mx * 0.5) 0.0 else mn, mx, 3)
    val colors = series.indices.map { look.series(it, series[it].tone) }
    val base = min(max(0.0, scale.lo), scale.hi)
    // Overlapping washes muddy each other: the more lines, the fainter each.
    val wash = if (content.area) (if (visible.size > 1) 0.06f else 0.14f) else 0.06f
    val washed = content.area || visible.size == 1
    val cursor = ctx.selected?.takeIf { it < n }
    val measurer = rememberTextMeasurer(cacheSize = 64)
    val tick = vizStyle(10.5f, look.muted, mono = true)
    val density = LocalDensity.current
    BoxWithConstraints {
        val width = maxWidth.value
        // As many x labels as fit, evenly spread, always the first and the last.
        val room = max(((width - 38 - 40) / 56).toInt(), 2)
        val every = max(ceil(n.toDouble() / min(room, n)).toInt(), 1)
        val shown = (0 until n).filter { it % every == 0 || it == n - 1 }.filter { it == n - 1 || n - 1 - it >= every / 2 + 1 || every == 1 }
        // What each x label may take of the axis; those at its ends are drawn inwards.
        val slot = max((width - 78) / max(shown.size, 1) - 4, 24f)
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            axisName(content.yLabel, content.unit)?.let { Caption(it, look) }
            if (series.size > 1) {
                FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    series.forEachIndexed { i, s ->
                        val off = i in ctx.hidden
                        Row(
                            Modifier.height(26.dp).clip(CircleShape).border(1.dp, if (off) look.grid else look.hairline, CircleShape)
                                .vizTap { ctx.toggle(i, series.size) }
                                .semantics { stateDescription = if (off) "Hidden" else "Shown" }
                                .padding(horizontal = 9.dp),
                            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            Box(Modifier.size(10.dp, 2.dp).background(if (off) look.muted.copy(alpha = 0.4f) else colors[i], CircleShape))
                            Text(
                                s.label,
                                style = vizStyle(12f, if (off) look.muted.copy(alpha = 0.7f) else look.fg.copy(alpha = 0.85f))
                                    .copy(textDecoration = if (off) TextDecoration.LineThrough else null),
                                maxLines = 1, overflow = TextOverflow.Ellipsis,
                            )
                        }
                    }
                }
            }
            VizInset(look, padding = PaddingValues(10.dp)) {
                val ticks = scale.ticks
                val yWidth = ticks.maxOf { measurer.measure(VizFormat.tick(it, scale.step), tick).size.width }
                val left = with(density) { yWidth.toDp() } + 6.dp
                Box(Modifier.fillMaxWidth()) {
                    Column {
                        Canvas(
                            Modifier.fillMaxWidth().height(161.5f.dp)
                                .pointerInput(ctx, n) {
                                    detectTapGestures(onLongPress = { menu() }) { p ->
                                        val from = left.toPx()
                                        val frac = (p.x - from) / max(size.width - from, 1f)
                                        ctx.pick((frac * (n - 1)).roundToInt().coerceIn(0, max(n - 1, 0)))
                                    }
                                }
                                .semantics {
                                    contentDescription = series.joinToString("; ") { s ->
                                        s.label + ": " + s.values.indices.joinToString(", ") { "${xLabels.getOrElse(it) { "" }} ${s.values[it]?.let(VizFormat::number) ?: "no value"}" }
                                    }.take(2000)
                                },
                        ) {
                            val x0 = left.toPx()
                            val top = 1.5f.dp.toPx()
                            val plotW = size.width - x0
                            val plotH = size.height - top - 2.dp.toPx()
                            fun x(i: Int): Float = x0 + plotW * i / max(n - 1, 1)
                            fun y(v: Double): Float = top + plotH * (1 - scale.frac(v).toFloat())
                            val one = 1.dp.toPx()
                            for (t in ticks) {
                                drawRect(if (t == 0.0) look.hairline else look.grid, Offset(x0, y(t) - one / 2), Size(plotW, one))
                                val text = measurer.measure(VizFormat.tick(t, scale.step), tick)
                                drawText(text, topLeft = Offset(yWidth - text.size.width.toFloat(), y(t) - text.size.height / 2f))
                            }
                            // The plot reveals left to right, overhanging a little so the dots at its ends aren't cut.
                            val over = 8.dp.toPx()
                            clipRect(x0 - over, -over, x0 - over + (plotW + 2 * over) * ctx.enter, size.height + over) {
                                for (s in visible) {
                                    val runs = points(series[s].values).groupBy { it.run }.values
                                    for (run in runs) {
                                        if (run.size == 1 && run[0].alone) {
                                            drawCircle(colors[s], 3.1f.dp.toPx(), Offset(x(run[0].x), y(run[0].y)))
                                            continue
                                        }
                                        val p = run.map { Offset(x(it.x), y(it.y)) }
                                        if (washed) {
                                            val area = Path().apply {
                                                monotone(p)
                                                lineTo(p.last().x, y(base))
                                                lineTo(p.first().x, y(base))
                                                close()
                                            }
                                            drawPath(area, colors[s].copy(alpha = wash))
                                        }
                                        drawPath(
                                            Path().apply { monotone(p) }, colors[s],
                                            style = Stroke(2.dp.toPx(), cap = StrokeCap.Round, join = StrokeJoin.Round),
                                        )
                                    }
                                }
                                if (cursor != null) {
                                    drawRect(look.fg.copy(alpha = 0.24f), Offset(x(cursor) - one / 2, top), Size(one, plotH))
                                    for (s in visible) {
                                        val v = series[s].values.getOrNull(cursor) ?: continue
                                        drawCircle(look.gap, 6.2f.dp.toPx(), Offset(x(cursor), y(v)))
                                        drawCircle(colors[s], 4.1f.dp.toPx(), Offset(x(cursor), y(v)))
                                    }
                                } else if (ctx.enter >= 1f) {
                                    // The latest value, marked at each line's end.
                                    for (s in visible) {
                                        val p = points(series[s].values).lastOrNull() ?: continue
                                        drawCircle(look.gap, 5.2f.dp.toPx(), Offset(x(p.x), y(p.y)))
                                        drawCircle(colors[s], 3.1f.dp.toPx(), Offset(x(p.x), y(p.y)))
                                    }
                                }
                            }
                        }
                        // The names along x: each centred on its place, the end ones drawn inwards.
                        Layout(
                            content = {
                                for (i in shown) {
                                    VizText(xLabels[i], vizStyle(11f, if (cursor == i) look.fg else look.muted))
                                }
                            },
                            modifier = Modifier.fillMaxWidth().height(16.dp),
                        ) { parts, constraints ->
                            val placed = parts.map { it.measure(Constraints(maxWidth = slot.dp.roundToPx())) }
                            val x0 = left.roundToPx()
                            val plotW = constraints.maxWidth - x0
                            layout(constraints.maxWidth, constraints.maxHeight) {
                                placed.forEachIndexed { k, p ->
                                    val i = shown[k]
                                    val x = x0 + plotW * i / max(n - 1, 1)
                                    val at = when (i) {
                                        0 -> x
                                        n - 1 -> x - p.width
                                        else -> x - p.width / 2
                                    }
                                    p.place(at, constraints.maxHeight - p.height)
                                }
                            }
                        }
                    }
                    if (cursor != null) {
                        val leftHalf = cursor.toFloat() / max(n - 1, 1) <= 0.5f
                        BoxWithConstraints(Modifier.matchParentSize()) {
                            val x = left + (maxWidth - left) * (cursor.toFloat() / max(n - 1, 1))
                            VizReadout(
                                look,
                                Modifier.align(if (leftHalf) Alignment.TopStart else Alignment.TopEnd)
                                    .padding(start = if (leftHalf) x + 12.dp else 0.dp, end = if (leftHalf) 0.dp else maxWidth - x + 12.dp, top = 4.dp)
                                    .widthIn(min = 120.dp, max = 220.dp),
                            ) {
                                Text(xLabels[cursor], style = vizStyle(11f, look.muted), maxLines = 1)
                                for (s in visible) {
                                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                        Box(Modifier.size(10.dp, 2.dp).background(colors[s], CircleShape))
                                        Text(
                                            series[s].values.getOrNull(cursor)?.let { VizFormat.withUnit(VizFormat.number(it), content.unit) } ?: VizDataTable.NONE,
                                            style = vizStyle(12f, look.fg, FontWeight.SemiBold, mono = true), maxLines = 1,
                                            modifier = Modifier.monoLine(12f),
                                        )
                                        Text(series[s].label, style = vizStyle(12f, look.muted), maxLines = 1, overflow = TextOverflow.Ellipsis)
                                    }
                                }
                            }
                        }
                    }
                }
            }
            content.xLabel?.let { Caption(it, look, Modifier.fillMaxWidth(), TextAlign.Center) }
        }
    }
}

// Donut

private const val DONUT = 164f

/** A ring's sector as Swift Charts cuts it: corners rounded, and a straight-sided gap to each neighbour. */
private fun DrawScope.sector(color: Color, outer: Float, inner: Float, from: Float, sweep: Float, inset: Float, corner: Float) {
    if (sweep <= 0f) return
    // The shape drawn a corner's width inside, then stroked that wide with round joins.
    val big = outer - corner
    val small = inner + corner
    fun trim(r: Float) = Math.toDegrees(asin(((inset + corner) / r).coerceIn(0f, 1f).toDouble())).toFloat()
    val path = android.graphics.Path()
    path.arcTo(center.x - big, center.y - big, center.x + big, center.y + big, from + trim(big), max(sweep - 2 * trim(big), 0.01f), true)
    val back = max(sweep - 2 * trim(small), 0.01f)
    path.arcTo(center.x - small, center.y - small, center.x + small, center.y + small, from + sweep / 2 + back / 2, -back, false)
    path.close()
    val paint = android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG)
    paint.color = color.toArgb()
    paint.style = android.graphics.Paint.Style.FILL_AND_STROKE
    paint.strokeWidth = corner * 2
    paint.strokeJoin = android.graphics.Paint.Join.ROUND
    drawIntoCanvas { it.nativeCanvas.drawPath(path, paint) }
}
private const val THICK = 19f

/** A number at the donut's middle: as large as fits, down to half. */
@Composable
private fun FitText(text: String, size: Float, color: Color, width: Float, weight: FontWeight = FontWeight.SemiBold, least: Float = 0.5f) {
    val measurer = rememberTextMeasurer()
    val style = vizStyle(size, color, weight)
    val room = with(LocalDensity.current) { width.dp.toPx() }
    val natural = measurer.measure(text, style, maxLines = 1, softWrap = false).size.width
    val fitted = if (natural > room) vizStyle(size * max(room / natural, least), color, weight) else style
    Text(text, style = fitted, maxLines = 1, overflow = TextOverflow.Ellipsis)
}

@Composable
fun VizDonut(content: VizContent.Donut, ctx: VizContext) {
    val menu = LocalVizMenu.current
    val look = ctx.look
    val parts = content.parts
    val colors = parts.indices.map { look.series(it, parts[it].tone) }
    val total = parts.sumOf { it.value }
    val picked = ctx.selected?.takeIf { it < parts.size }
    fun read(v: Double) = VizFormat.withUnit(VizFormat.number(v), content.unit)
    VizInset(look, padding = PaddingValues(18.dp)) {
        Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(14.dp)) {
            Box(Modifier.size(DONUT.dp), contentAlignment = Alignment.Center) {
                Canvas(
                    Modifier.fillMaxSize().pointerInput(ctx) {
                        detectTapGestures(onLongPress = { menu() }) { p ->
                            // Which part the tap landed on: by its angle, within the ring.
                            val dx = p.x - size.width / 2f
                            val dy = p.y - size.height / 2f
                            val r = hypot(dx, dy) / density
                            val outer = DONUT / 2 - 4
                            if (r > outer + 8 || r < outer - THICK - 8) {
                                ctx.pick(null)
                                return@detectTapGestures
                            }
                            var angle = (atan2(dy, dx) + PI / 2) / (2 * PI)
                            if (angle < 0) angle += 1.0
                            var acc = 0.0
                            val hit = if (total > 0) parts.indices.firstOrNull { acc += parts[it].value / total; angle <= acc } ?: parts.lastIndex else null
                            ctx.pick(hit)
                        }
                    }.clearAndSetSemantics { },
                ) {
                    val outer = (DONUT / 2 - 4).dp.toPx()
                    val thick = THICK.dp.toPx()
                    val middle = outer - thick / 2
                    fun ring(color: Color, radius: Float, width: Float, from: Float, sweep: Float) = drawArc(
                        color, from, sweep, useCenter = false, topLeft = center - Offset(radius, radius),
                        size = Size(radius * 2, radius * 2), style = Stroke(width),
                    )
                    ring(look.grid, middle, thick, 0f, 360f)
                    if (total <= 0) return@Canvas
                    // The parts sweep round as the entrance plays.
                    var from = -90f
                    parts.forEachIndexed { i, part ->
                        val sweep = (part.value / total).toFloat() * 360f * ctx.enter
                        val on = picked == i
                        val grow = if (on) 3.dp.toPx() else 0f
                        val color = colors[i].copy(alpha = colors[i].alpha * if (picked == null || on) 1f else 0.4f)
                        if (parts.size > 1) sector(color, outer + grow, outer - thick, from, sweep, 1.2f.dp.toPx(), 1.5f.dp.toPx())
                        else ring(color, middle + grow / 2, thick + grow, from, sweep)
                        from += sweep
                    }
                }
                val inside = DONUT - THICK * 2 - 20
                Column(Modifier.width(inside.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(1.dp)) {
                    if (picked != null) {
                        FitText(read(parts[picked].value), 21f, look.fg, inside)
                        Text(parts[picked].label, style = vizStyle(11.5f, look.muted), maxLines = 1, overflow = TextOverflow.Ellipsis)
                        Text(VizFormat.share(parts[picked].value, total), style = vizStyle(11f, look.muted, mono = true), maxLines = 1)
                    } else {
                        FitText(read(total), 21f, look.fg, inside)
                        Text("Total", style = vizStyle(11.5f, look.muted))
                    }
                }
            }
            Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                parts.forEachIndexed { i, part ->
                    Row(
                        Modifier.fillMaxWidth().height(30.dp).alpha(max(ctx.presence(i), 0.5f)).clip(RoundedCornerShape(7.dp))
                            .background(if (picked == i) look.fg.copy(alpha = 0.05f) else Color.Transparent)
                            .vizTap { ctx.pick(i) }.semantics(mergeDescendants = true) {}.padding(horizontal = 8.dp),
                        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        Box(Modifier.size(10.dp).background(colors[i], RoundedCornerShape(2.5.dp)))
                        VizText(part.label, vizStyle(13f, look.fg), Modifier.weight(1f), onTap = { ctx.pick(i) })
                        Text(read(part.value), style = vizStyle(12.5f, look.fg.copy(alpha = 0.85f), mono = true), maxLines = 1)
                        Text(
                            VizFormat.share(part.value, total, 0), style = vizStyle(12f, look.muted, mono = true), maxLines = 1,
                            textAlign = TextAlign.End, modifier = Modifier.width(40.dp),
                        )
                    }
                }
            }
        }
    }
}

// Stats

/** A delta's direction from its sign: up, down, or flat (unsigned). */
fun vizDirection(delta: String): Int = when (delta.trim().firstOrNull()) {
    '+', '↑', '▲' -> 1
    '-', '−', '–', '↓', '▼' -> -1
    else -> 0
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun VizStats(tiles: List<VizTile>, ctx: VizContext) {
    val look = ctx.look
    val measurer = rememberTextMeasurer()
    BoxWithConstraints {
        val room = with(LocalDensity.current) { ((maxWidth - 8.dp) / 2 - 26.dp).toPx() }
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            for (row in tiles.indices.chunked(2)) {
                Row(Modifier.height(IntrinsicSize.Max), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    for (i in row) {
                        val tile = tiles[i]
                        val status = if (tile.tone != null) look.tone(tile.tone) else look.muted
                        val accent = if (tile.tone == null || tile.tone == VizTone.Neutral) look.sky else look.tone(tile.tone)
                        VizInset(
                            look,
                            Modifier.weight(1f).fillMaxHeight().alpha(0.25f + 0.75f * vizArrive(ctx.enter, i, tiles.size))
                                .semantics(mergeDescendants = true) {},
                            padding = PaddingValues(start = 13.dp, end = 13.dp, top = 12.dp, bottom = if (tile.trend == null) 12.dp else 8.dp),
                        ) {
                            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                VizText(tile.label, vizStyle(12.5f, look.muted))
                                FlowRow(horizontalArrangement = Arrangement.spacedBy(7.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                                    if (tile.value.length > 10) {
                                        // Words, or a long figure: smaller, and on as many lines as it takes.
                                        VizText(tile.value, vizStyle(17f, look.fg, FontWeight.SemiBold), maxLines = Int.MAX_VALUE)
                                    } else {
                                        val style = vizStyle(24f, look.fg, FontWeight.SemiBold).copy(letterSpacing = (-0.035f).em)
                                        val natural = measurer.measure(tile.value, style, maxLines = 1, softWrap = false).size.width
                                        Text(
                                            tile.value, maxLines = 1,
                                            style = if (natural > room) style.copy(fontSize = style.fontSize * max(room / natural, 0.7f)) else style,
                                        )
                                    }
                                    tile.delta?.let { delta ->
                                        val dir = vizDirection(delta)
                                        Row(
                                            Modifier.padding(top = 6.dp).height(20.dp).background(status.copy(alpha = 0.12f), CircleShape).padding(horizontal = 7.dp),
                                            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(2.dp),
                                        ) {
                                            if (dir != 0) VizIcon(if (dir > 0) VizIcons.UP_RIGHT else VizIcons.DOWN_RIGHT, status, 9.5f)
                                            Text(delta, style = vizStyle(12f, status, FontWeight.Medium), maxLines = 1)
                                        }
                                    }
                                }
                                tile.trend?.let { Sparkline(it, look.muted.copy(alpha = 0.85f), accent, look.gap, ctx.enter) }
                            }
                        }
                    }
                }
            }
        }
    }
}

/** A trend of recent values: a quiet line over a wash of the tile's colour, its latest value marked. */
@Composable
private fun Sparkline(values: List<Double>, line: Color, accent: Color, gap: Color, reveal: Float) {
    Canvas(Modifier.fillMaxWidth().height(30.dp).clearAndSetSemantics { }) {
        val n = values.size
        if (n == 0) return@Canvas
        val lo = values.min()
        val hi = values.max()
        val pad = if (hi - lo > VizScale.LEAST) (hi - lo) * 0.1 else 1.0
        fun x(i: Int) = size.width * i / max(n - 1, 1)
        fun y(v: Double) = (size.height * (1 - (v - (lo - pad)) / (hi - lo + 2 * pad))).toFloat()
        val p = values.indices.map { Offset(x(it), y(values[it])) }
        clipRect(-8f, -8f, -8f + (size.width + 16f) * reveal, size.height + 8f) {
            val area = Path().apply {
                monotone(p)
                lineTo(p.last().x, size.height)
                lineTo(p.first().x, size.height)
                close()
            }
            drawPath(area, accent.copy(alpha = 0.09f))
            drawPath(Path().apply { monotone(p) }, line, style = Stroke(1.5.dp.toPx(), cap = StrokeCap.Round))
        }
        if (reveal >= 1f) {
            drawCircle(gap, 3.9f.dp.toPx(), p.last())
            drawCircle(accent, 2.5f.dp.toPx(), p.last())
        }
    }
}

// Table

/**
 * A table's rows (or a chart's values, on its Data view): figures right-aligned in mono, exact; it
 * scrolls sideways rather than wrapping a number.
 */
@Composable
fun VizTable(columns: List<String>, rows: List<VizRow>, look: VizLook) {
    val numeric = remember(columns, rows) {
        columns.indices.map { c ->
            rows.any { it.cells.getOrNull(c) is VizCell.Number } &&
                rows.all { val cell = it.cells.getOrNull(c); cell !is VizCell.Text || cell.value.isEmpty() || cell.value == VizDataTable.NONE }
        }
    }
    val widths = remember(columns, rows) {
        columns.indices.map { c ->
            val longest = rows.maxOfOrNull {
                when (val cell = it.cells.getOrNull(c)) {
                    is VizCell.Number -> VizFormat.exact(cell.value).length
                    is VizCell.Text -> min(cell.value.length, 26)
                    null -> 0
                }
            } ?: 4
            (max(longest, min(columns[c].length, 18)) * 7.6f + 24).coerceIn(60f, 250f)
        }
    }
    BoxWithConstraints {
        val width = maxWidth.value
        val total = widths.sum() + 8
        val stretch = if (width > total) (width - 8) / (total - 8) else 1f
        val spans = widths.map { it * stretch - 20 }
        val across = (spans.sum() + 20 * spans.size).dp
        val shape = RoundedCornerShape(10.dp)
        Box {
            Box(Modifier.horizontalScroll(rememberScrollState())) {
                Column(
                    Modifier.background(look.inset, shape)
                        .border(0.75.dp, look.fg.copy(alpha = if (look.dark) 0.05f else 0.06f), shape)
                        .padding(start = 4.dp, end = 4.dp, bottom = 4.dp),
                ) {
                    // Headings that are all blank take no row.
                    if (!columns.all { it.isBlank() }) {
                        Row(
                            Modifier.width(across).drawBehind {
                                drawRect(look.hairline, Offset(0f, size.height - 1.dp.toPx()), Size(size.width, 1.dp.toPx()))
                            }.padding(vertical = 8.dp),
                            verticalAlignment = Alignment.Bottom,
                        ) {
                            columns.forEachIndexed { c, name ->
                                VizText(
                                    name, vizStyle(12f, look.muted, FontWeight.Medium),
                                    Modifier.padding(horizontal = 10.dp).width(spans[c].dp), maxLines = 3,
                                    align = if (numeric[c]) TextAlign.End else TextAlign.Start,
                                )
                            }
                        }
                    }
                    // Past a screenful or two it scrolls in place, under its headings.
                    if (rows.size > 100) {
                        LazyColumn(Modifier.width(across).height(480.dp)) {
                            items(rows.size) { TableRow(rows, it, columns.size, spans, numeric, look, across) }
                        }
                    } else {
                        for (r in rows.indices) TableRow(rows, r, columns.size, spans, numeric, look, across)
                    }
                }
            }
            // Wider than the column: it scrolls sideways, and a fade at the edge says so.
            if (total > width + 1) {
                Box(
                    Modifier.matchParentSize().clip(RoundedCornerShape(topEnd = 10.dp, bottomEnd = 10.dp)).drawBehind {
                        val w = 28.dp.toPx()
                        drawRect(
                            Brush.horizontalGradient(listOf(look.gap.copy(alpha = 0f), look.gap.copy(alpha = 0.9f)), size.width - w, size.width),
                            Offset(size.width - w, 0f), Size(w, size.height),
                        )
                    },
                )
            }
        }
    }
}

@Composable
private fun TableRow(rows: List<VizRow>, r: Int, columns: Int, spans: List<Float>, numeric: List<Boolean>, look: VizLook, across: androidx.compose.ui.unit.Dp) {
    val row = rows[r]
    val tint = row.tone?.let(look::tone)
    Row(
        Modifier.width(across).drawBehind {
            if (tint != null) {
                drawRoundRect(tint.copy(alpha = 0.07f), cornerRadius = CornerRadius(6.dp.toPx()))
                drawRoundRect(tint, Offset(0f, 5.dp.toPx()), Size(2.dp.toPx(), size.height - 10.dp.toPx()), CornerRadius(1.dp.toPx()))
            }
            if (r + 1 < rows.size) drawRect(look.grid, Offset(0f, size.height - 1.dp.toPx()), Size(size.width, 1.dp.toPx()))
        }.padding(vertical = 8.dp).semantics(mergeDescendants = true) {},
    ) {
        for (c in 0 until columns) {
            val ink = look.fg.copy(alpha = if (c == 0) 1f else 0.86f)
            val cell = Modifier.padding(horizontal = 10.dp).width(spans[c].dp)
            val align = if (numeric[c]) TextAlign.End else TextAlign.Start
            when (val value = row.cells.getOrNull(c)) {
                // A table is where the exact figure lives: grouped, never abbreviated.
                is VizCell.Number -> Text(VizFormat.exact(value.value), style = vizStyle(12.5f, ink, mono = true), maxLines = 1, textAlign = align, modifier = cell.monoLine(12.5f))
                is VizCell.Text -> VizText(value.value, vizStyle(13f, ink), cell, maxLines = Int.MAX_VALUE, align = align)
                null -> Spacer(cell)
            }
        }
    }
}

// Heatmap

private const val HEAT_LABEL = 72f
private const val HEAT_GAP = 3f

@Composable
fun VizHeatmap(content: VizContent.Heatmap, ctx: VizContext) {
    val look = ctx.look
    val values = content.values
    val xLabels = content.xLabels
    val yLabels = content.yLabels
    val flat = values.flatMap { it.filterNotNull() }
    val mn = flat.minOrNull() ?: 0.0
    val mx = flat.maxOrNull() ?: 0.0
    // Values on both sides of zero diverge from it (two hues); otherwise one hue, light to dark.
    val diverging = mn < 0 && mx > 0
    val reach = max(abs(mn), abs(mx))
    val span = if (mx > mn) mx - mn else 1.0
    val cols = max(xLabels.size, 1)
    fun read(v: Double?) = if (v == null) VizDataTable.NONE else VizFormat.withUnit(VizFormat.number(v), content.unit)
    val picked = ctx.selected?.takeIf { it < cols * yLabels.size }?.let { it / cols to it % cols }
    val measurer = rememberTextMeasurer(cacheSize = 256)
    BoxWithConstraints {
        // Cells keep a size that can be told apart and tapped: past it the grid scrolls sideways.
        val cellW = max((maxWidth.value - 24 - HEAT_LABEL) / cols - HEAT_GAP, 14f)
        val every = max(ceil(40f / (cellW + HEAT_GAP)).toInt(), 1)
        val keyWidth = if (maxWidth > 300.dp) 104.dp else 60.dp

        @Composable
        fun GridRow(r: Int) {
            Row(horizontalArrangement = Arrangement.spacedBy(HEAT_GAP.dp), verticalAlignment = Alignment.CenterVertically) {
                VizText(
                    yLabels.getOrElse(r) { "" }, vizStyle(12f, if (picked?.first == r) look.fg else look.muted),
                    Modifier.width((HEAT_LABEL - HEAT_GAP).dp).padding(end = 8.dp),
                )
                values[r].forEachIndexed { c, v ->
                    val ix = r * cols + c
                    val on = ctx.selected == ix
                    val strength = if (v == null) 0.0 else if (diverging) abs(v) / reach else (v - mn) / span
                    val s = strength.coerceIn(0.0, 1.0).toFloat()
                    val color = if (diverging && v != null && v < 0) look.failed else look.sky
                    val onDark = look.dark == (s < 0.55f)
                    val enter = vizArrive(ctx.enter, c, cols)
                    val ink = if (onDark) Color.White.copy(alpha = 0.92f * enter) else Color.Black.copy(alpha = 0.8f * enter)
                    val style = vizStyle(11f, ink, mono = true)
                    val small = vizStyle(6.6f, ink, mono = true)
                    Canvas(
                        Modifier.size(cellW.dp, 26.dp).vizTap(quiet = true) { ctx.pick(ix) }
                            .semantics { contentDescription = "${yLabels.getOrElse(r) { "" }} · ${xLabels.getOrElse(c) { "" }}: ${if (v == null) "no value" else read(v)}" },
                    ) {
                        val corner = CornerRadius(4.dp.toPx())
                        if (v != null) drawRoundRect(color.copy(alpha = (0.07f + s * 0.85f) * enter), size = size, cornerRadius = corner)
                        if (v != null && cellW >= 30) {
                            val number = VizFormat.number(v)
                            var text = measurer.measure(number, style, maxLines = 1, softWrap = false)
                            if (text.size.width > size.width - 2) {
                                val fit = (11f * (size.width - 2) / text.size.width)
                                text = measurer.measure(number, if (fit <= 6.6f) small else style.copy(fontSize = style.fontSize * (fit / 11f)), maxLines = 1, softWrap = false)
                            }
                            drawText(text, topLeft = Offset((size.width - text.size.width) / 2f, (size.height - text.size.height) / 2f))
                        }
                        if (on) {
                            drawRoundRect(look.fg.copy(alpha = 0.7f), size = size, cornerRadius = corner, style = Stroke(1.5.dp.toPx()))
                        } else if (v == null) {
                            // A cell with no value is a gap, not the palest colour.
                            val dash = 3.dp.toPx()
                            drawRoundRect(look.hairline, size = size, cornerRadius = corner, style = Stroke(1.dp.toPx(), pathEffect = PathEffect.dashPathEffect(floatArrayOf(dash, dash))))
                        }
                    }
                }
            }
        }

        Column(horizontalAlignment = Alignment.End, verticalArrangement = Arrangement.spacedBy(8.dp)) {
            VizInset(look, padding = PaddingValues(0.dp)) {
                Box(Modifier.horizontalScroll(rememberScrollState())) {
                    Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(HEAT_GAP.dp)) {
                        Row(horizontalArrangement = Arrangement.spacedBy(HEAT_GAP.dp)) {
                            Spacer(Modifier.width((HEAT_LABEL - HEAT_GAP).dp))
                            // Where not every column has room for its name, each takes the columns it skips.
                            for (c in xLabels.indices step every) {
                                VizText(
                                    xLabels[c], vizStyle(11f, if (picked?.second == c) look.fg else look.muted),
                                    Modifier.width((min(every, cols - c) * (cellW + HEAT_GAP) - HEAT_GAP).dp),
                                    align = if (every > 1) TextAlign.Start else TextAlign.Center,
                                )
                            }
                        }
                        if (values.size > 60) {
                            Column(Modifier.height(480.dp).verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(HEAT_GAP.dp)) {
                                for (r in values.indices) GridRow(r)
                            }
                        } else {
                            for (r in values.indices) GridRow(r)
                        }
                    }
                }
            }
            val small = vizStyle(11f, look.muted, mono = true)
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Box(Modifier.weight(1f)) {
                    val row = picked?.let { values.getOrNull(it.first) }
                    if (picked != null && row != null && picked.second < row.size) {
                        Text(
                            buildAnnotatedString {
                                append("${yLabels[picked.first]} · ${xLabels[picked.second]}: ")
                                withStyle(SpanStyle(color = look.fg, fontWeight = FontWeight.SemiBold)) { append(read(row[picked.second])) }
                            },
                            style = small, maxLines = 1, overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
                Text(read(if (diverging) -reach else mn), style = small, maxLines = 1)
                Box(
                    Modifier.width(keyWidth).height(6.dp).background(
                        Brush.horizontalGradient(
                            if (diverging) listOf(look.failed.copy(alpha = 0.9f), look.sky.copy(alpha = 0.9f))
                            else listOf(look.sky.copy(alpha = 0.07f), look.sky.copy(alpha = 0.92f)),
                        ),
                        CircleShape,
                    ),
                )
                Text(read(if (diverging) reach else mx), style = small, maxLines = 1)
            }
        }
    }
}

// Treemap

private const val TREEMAP_HEIGHT = 230f

@Composable
fun VizTreemap(content: VizContent.Treemap, ctx: VizContext) {
    val look = ctx.look
    val items = content.items
    fun read(v: Double) = VizFormat.withUnit(VizFormat.number(v), content.unit)
    val total = items.sumOf { it.value }
    val biggest = max(items.maxOfOrNull { it.value } ?: 1.0, Double.MIN_VALUE)
    val byWeight = items.indices.sortedByDescending { items[it].value }
    BoxWithConstraints(Modifier.fillMaxWidth().height(TREEMAP_HEIGHT.dp)) {
        val width = maxWidth.value
        val tiles = remember(items, width) { VizLayout.squarify(items.map { it.value }, width, TREEMAP_HEIGHT) }
        items.forEachIndexed { i, item ->
            val r = tiles[i]
            // Untoned tiles are quiet greys stepped by weight, so a toned one stands out.
            val toned = item.tone != null
            val color = if (toned) look.tone(item.tone) else look.fg
            val k = sqrt(max(item.value / biggest, 0.0)).toFloat()
            val picked = ctx.selected == i
            val strength = (if (toned) 0.16f + 0.22f * k else 0.03f + 0.07f * k) + (if (picked) (if (toned) 0.1f else 0.04f) else 0f)
            val w = max(r.width - 3, 0f)
            val h = max(r.height - 3, 0f)
            val enter = vizArrive(ctx.enter, byWeight.indexOf(i), items.size)
            val shape = RoundedCornerShape(6.dp)
            Column(
                Modifier.offset((r.x + 1.5f).dp, (r.y + 1.5f).dp).size(w.dp, h.dp).alpha(max(ctx.presence(i), 0.45f)).clip(shape)
                    .background(color.copy(alpha = strength * enter))
                    .border(1.dp, color.copy(alpha = if (picked) 0.6f else if (toned) 0.32f else 0.07f), shape)
                    .vizTap { ctx.pick(i) }
                    .semantics(mergeDescendants = true) { contentDescription = "${item.label}, ${read(item.value)}, ${VizFormat.share(item.value, total)}" }
                    .padding(8.dp),
                verticalArrangement = Arrangement.spacedBy(3.dp),
            ) {
                if (w > 54 && h > 30) {
                    Text(item.label, style = vizStyle(12f, look.fg, FontWeight.Medium), maxLines = 1, overflow = TextOverflow.Ellipsis)
                    if (h > 48) {
                        Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                            Text(read(item.value), style = vizStyle(11f, look.fg.copy(alpha = 0.8f), mono = true), maxLines = 1)
                            if (w > 96) Text(VizFormat.share(item.value, total, 0), style = vizStyle(11f, look.muted, mono = true), maxLines = 1)
                        }
                    }
                }
            }
        }
        val s = ctx.selected
        if (s != null && s < items.size) {
            val r = tiles[s]
            // Clear of the tile it reads: in the other half, on the tile's side.
            val align = if (r.midX < width / 2) {
                if (r.midY < TREEMAP_HEIGHT / 2) Alignment.BottomStart else Alignment.TopStart
            } else {
                if (r.midY < TREEMAP_HEIGHT / 2) Alignment.BottomEnd else Alignment.TopEnd
            }
            VizReadout(look, Modifier.align(align).padding(8.dp).widthIn(max = 240.dp)) {
                Text(items[s].label, style = vizStyle(12f, look.fg, FontWeight.Medium))
                Text("${read(items[s].value)} · ${VizFormat.share(items[s].value, total)}", style = vizStyle(11.5f, look.muted, mono = true))
            }
        }
    }
}
