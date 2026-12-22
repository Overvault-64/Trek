package dev.trek.mobile.viz

import androidx.compose.ui.platform.LocalDensity
import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlin.math.ceil
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.sqrt

// Diagrams of structure rather than values: timelines, flows and layer stacks, laid out as the
// computer lays them out. Trek on iPhone's VizDiagrams.swift.

// Timeline

private const val ROW_H = 30f
private const val LABEL_W = 100f

/** The widest a name on the axis may be. */
private const val NAME_W = 84f

/** Where an event starts and ends on the axis, and whether it is a milestone (no end). */
private data class Span(val start: Double, val end: Double, val milestone: Boolean)

private class Mark(val at: Double, val label: String, val grid: Double)

private class TimelineRow(val label: String?, val members: List<Int>)

@Composable
fun VizTimeline(content: VizContent.Timeline, ctx: VizContext) {
    val look = ctx.look
    val events = content.events
    val ticks = content.ticks
    fun at(p: VizTime): Double = when (p) {
        is VizTime.Number -> p.value
        is VizTime.Tick -> max(ticks?.indexOf(p.value) ?: 0, 0).toDouble()
    }
    val spans = events.map { e ->
        val start = at(e.start)
        val end = e.end
        when {
            end == null && ticks != null -> Span(start + 0.5, start + 0.5, true)
            end == null -> Span(start, start, true)
            // A tick names a whole slot: Oct to Nov runs to the end of November.
            ticks != null -> Span(start, at(end) + 1, false)
            else -> Span(start, at(end), false)
        }
    }
    fun whenIs(p: VizTime): String = when (p) {
        is VizTime.Number -> VizFormat.withUnit(VizFormat.tick(p.value, 1.0), content.unit)
        is VizTime.Tick -> p.value
    }

    // The axis: the ticks' slots, or a nice scale over the numbers.
    val lo: Double
    val hi: Double
    var marks: List<Mark>
    if (ticks != null) {
        lo = 0.0
        hi = ticks.size.toDouble()
        marks = ticks.mapIndexed { i, t -> Mark(i + 0.5, t, i.toDouble()) }
    } else {
        val scale = VizScale.nice(spans.minOfOrNull { it.start } ?: 0.0, spans.maxOfOrNull { it.end } ?: 1.0, 4)
        lo = scale.lo
        hi = scale.hi
        marks = scale.ticks.map { Mark(it, VizFormat.withUnit(VizFormat.tick(it, scale.step), content.unit), it) }
    }
    fun frac(v: Double): Float = (if (hi > lo) (v - lo) / (hi - lo) else 0.0).toFloat()

    val lanes = events.mapNotNull { it.lane?.ifEmpty { null } }.distinct()
    val laned = events.any { it.lane != null }
    // Rows: one per event, or per lane with its events packed into as few rows as fit.
    val rows: List<TimelineRow> = if (laned) {
        val all = lanes + if (events.any { it.lane.isNullOrEmpty() }) listOf("") else emptyList()
        all.flatMap { lane ->
            val members = events.indices.filter { (events[it].lane ?: "") == lane }
            // Touching spans share a row; a milestone keeps room for its label.
            val packed = VizLayout.pack(
                members.map { spans[it].start to if (spans[it].milestone) spans[it].start + (hi - lo) * 0.18 else spans[it].end },
                0.0,
            )
            (0 until (packed.maxOrNull() ?: -1) + 1).map { r ->
                TimelineRow(if (r == 0) lane.ifEmpty { "Other" } else null, members.filterIndexed { i, _ -> packed[i] == r })
            }
        }
    } else {
        events.indices.map { TimelineRow(events[it].label, listOf(it)) }
    }
    val picked = ctx.selected

    BoxWithConstraints {
        val width = maxWidth.value
        // As many names along the axis as have room, the rest left out evenly.
        val widest = min((marks.maxOfOrNull { it.label.length } ?: 0) * 6.5f, NAME_W)
        val every = max(ceil(marks.size * (widest + 8) / max(width - LABEL_W - 34, 80f)).toInt(), 1)
        val shown = marks.filterIndexed { i, _ -> i % every == 0 }
        val grid: List<Float> = if (ticks != null) {
            (0..ticks.size).filter { it % every == 0 || it == ticks.size }.map { it.toFloat() / max(ticks.size, 1) }
        } else {
            shown.map { frac(it.grid) }
        }
        VizInset(look) {
            Column(Modifier.padding(end = 10.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Row {
                    Spacer(Modifier.width(LABEL_W.dp))
                    AxisLabels(shown.map { frac(it.at) }, 16.dp, Modifier.weight(1f), widest = NAME_W.dp) { i ->
                        // Numbers in mono, so they line up; named ticks (months, phases) as words.
                        VizText(shown[i].label, vizStyle(if (ticks == null) 10.5f else 11.5f, look.muted, mono = ticks == null))
                    }
                }
                Row {
                    Column(Modifier.width(LABEL_W.dp)) {
                        rows.forEachIndexed { r, row ->
                            val solo = !laned && row.members.size == 1
                            VizText(
                                row.label ?: "",
                                vizStyle(
                                    12.5f, if (laned) look.fg else look.fg.copy(alpha = 0.86f * if (solo) ctx.presence(row.members[0]) else 1f),
                                    if (laned) FontWeight.Medium else FontWeight.Normal,
                                ),
                                Modifier.width(LABEL_W.dp).height(ROW_H.dp)
                                    .drawBehind {
                                        if (laned && row.label != null && r > 0) drawRect(look.hairline, size = Size(size.width, 1.dp.toPx()))
                                    }
                                    .padding(end = 10.dp, top = 7.dp),
                            )
                        }
                    }
                    BoxWithConstraints(Modifier.weight(1f).height((rows.size * ROW_H).dp)) {
                        val w = maxWidth.value
                        Canvas(Modifier.matchParentSize()) {
                            // The line at the far end falls outside the plot, as it does on the iPhone.
                            for (x in grid) if (x < 1f) drawRect(look.grid, Offset(x * size.width, 0f), Size(1.dp.toPx(), size.height))
                            if (laned) {
                                rows.forEachIndexed { r, row ->
                                    if (row.label != null && r > 0) drawRect(look.hairline, Offset(0f, (r * ROW_H).dp.toPx()), Size(size.width, 1.dp.toPx()))
                                }
                            }
                        }
                        rows.forEachIndexed { r, row ->
                            for (ix in row.members) {
                                val e = events[ix]
                                val said = e.end?.let { "${e.label}, ${whenIs(e.start)} to ${whenIs(it)}" } ?: "${e.label}, ${whenIs(e.start)}"
                                TimelineEvent(e, ix, events.size, spans[ix], laned, ::frac, w, r * ROW_H, said, ctx)
                            }
                        }
                        val p = picked
                        if (p != null && p < events.size) {
                            val r = rows.indexOfFirst { p in it.members }
                            if (r >= 0) {
                                val e = events[p]
                                val right = frac(spans[p].end) < 0.55f
                                // Beside the event, in the room it leaves: after it, or before it near the end.
                                Box(
                                    Modifier.fillMaxWidth().offset(y = (r * ROW_H + ROW_H / 2 - 26).dp).padding(
                                        start = if (right) (frac(spans[p].end) * w + 8).dp else 0.dp,
                                        end = if (right) 0.dp else max(w - frac(spans[p].start) * w + 8, 0f).dp,
                                    ),
                                    contentAlignment = if (right) Alignment.CenterStart else Alignment.CenterEnd,
                                ) {
                                    VizReadout(look, Modifier.wrapContentWidth(if (right) Alignment.Start else Alignment.End, unbounded = true)) {
                                        Text(e.label, style = vizStyle(12f, look.fg, FontWeight.Medium))
                                        Text(e.end?.let { "${whenIs(e.start)} – ${whenIs(it)}" } ?: whenIs(e.start), style = vizStyle(12f, look.muted))
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun TimelineEvent(
    e: VizEvent,
    ix: Int,
    count: Int,
    s: Span,
    laned: Boolean,
    frac: (Double) -> Float,
    w: Float,
    top: Float,
    said: String,
    ctx: VizContext,
) {
    val look = ctx.look
    val color = look.tone(e.tone)
    val presence = ctx.presence(ix)
    val on = ctx.selected == ix
    val grown = vizArrive(ctx.enter, ix, count)
    val tap = Modifier.vizTap(quiet = true) { ctx.pick(ix) }.semantics(mergeDescendants = true) { contentDescription = said }
    if (s.milestone) {
        // Its label ends where the axis does.
        Row(
            Modifier.offset((frac(s.start) * w - 7).dp, top.dp).width(max((1 - frac(s.start)) * w + 17, 14f).dp).height(ROW_H.dp)
                .alpha(grown).then(tap),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp),
        ) {
            Box(Modifier.size(14.dp), contentAlignment = Alignment.Center) {
                Box(Modifier.size(9.dp).rotate(45f).background(color.copy(alpha = color.alpha * presence)))
            }
            if (laned) Text(e.label, style = vizStyle(12f, look.fg.copy(alpha = 0.86f * presence)), maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    } else {
        val full = (frac(s.end) - frac(s.start)) * w
        val shape = RoundedCornerShape(4.dp)
        val fill = if (laned) (if (on) 0.34f else 0.2f * presence) else (if (on) 1f else 0.85f * presence)
        Box(
            Modifier.offset((frac(s.start) * w + 1).dp, (top + 5).dp).size(max(full * grown - 2, 4f).dp, 20.dp).clip(shape)
                .background(color.copy(alpha = color.alpha * fill))
                .then(if (laned) Modifier.border(1.dp, color.copy(alpha = 0.55f * presence), shape) else Modifier)
                .then(tap),
            contentAlignment = Alignment.CenterStart,
        ) {
            // Too short for a word: its name is in the list and on its tap, not a sliver here.
            if (laned && full >= 34) {
                Text(
                    e.label, style = vizStyle(11.5f, look.fg.copy(alpha = max(presence, 0.4f)), FontWeight.Medium), maxLines = 1,
                    overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(horizontal = 6.dp),
                )
            }
        }
    }
}

// Flow

@Composable
fun VizFlowChart(content: VizContent.Flow, ctx: VizContext) {
    val look = ctx.look
    val nodes = content.nodes
    val edges = content.edges
    val pairs = remember(content) {
        val index = HashMap<String, Int>()
        nodes.forEachIndexed { i, n -> index.putIfAbsent(n.id, i) }
        edges.map { (index[it.from] ?: 0) to (index[it.to] ?: 0) }
    }
    val names = remember(content) { nodes.mapNotNull { it.group }.distinct() }
    val groups = remember(content) { nodes.map { n -> n.group?.let { names.indexOf(it) } } }
    val layout = remember(content) { VizLayout.flow(nodes.size, pairs, groups) }
    val grouped = names.isNotEmpty()
    val backs = layout.back.any { it }
    // A group gets a container when one fits around its nodes and nobody else's; groups that
    // interleave with others are named on their nodes instead.
    val boxed = remember(content) {
        names.indices.map { g ->
            val members = nodes.indices.filter { groups[it] == g }
            val lo = members.minOfOrNull { layout.x[it] } ?: 0.0
            val hi = members.maxOfOrNull { layout.x[it] } ?: 0.0
            val r0 = members.minOfOrNull { layout.rank[it] } ?: 0
            val r1 = members.maxOfOrNull { layout.rank[it] } ?: 0
            nodes.indices.none { v -> groups[v] != g && layout.rank[v] in r0..r1 && layout.x[v] > lo - 0.99 && layout.x[v] < hi + 0.99 }
        }
    }
    val colors = nodes.map { if (it.tone != null) look.tone(it.tone) else look.muted }
    val picked = ctx.selected?.takeIf { it < nodes.size }
    fun linked(e: Int) = picked != null && (pairs[e].first == picked || pairs[e].second == picked)
    fun near(v: Int) = picked == null || picked == v || pairs.any { (a, b) -> (a == picked && b == v) || (b == picked && a == v) }

    VizInset(look, padding = PaddingValues(0.dp)) {
        BoxWithConstraints {
            val width = maxWidth.value
            val slots = layout.slots.toFloat()
            // Boxes side by side keep a width their names can be read at: past it the flow scrolls sideways.
            val inner = max(width - 24 - (if (backs) 26 else 0), slots * 88)
            val slotW = inner / slots
            val nodeW = max(min(slotW - 12, 220f), 40f)
            // Details when a node has room for them.
            val details = nodeW >= 118 && nodes.any { it.detail != null }
            val nodeH = if (details) 46f else 34f
            val gap = if (grouped) 52f else 38f
            val top = if (grouped) 26f else 6f
            fun rankTop(r: Int) = top + r * (nodeH + gap)
            val height = rankTop(layout.ranks - 1) + nodeH + (if (grouped) 14 else 8) + (if (backs) 4 else 0)

            Box(Modifier.horizontalScroll(rememberScrollState())) {
                Box(Modifier.padding(12.dp).size((inner + if (backs) 26 else 0).dp, height.dp)) {
                    Canvas(Modifier.matchParentSize().alpha(ctx.enter)) {
                        fun px(v: Float) = v.dp.toPx()
                        fun cx(v: Int) = px(slotW * (layout.x[v].toFloat() + 0.5f))
                        val edgeColor = look.fg.copy(alpha = if (look.dark) 0.26f else 0.24f)
                        val lit = picked?.let { if (nodes[it].tone != null) colors[it] else look.fg.copy(alpha = 0.75f) } ?: edgeColor
                        for (g in names.indices) {
                            if (!boxed[g]) continue
                            val members = nodes.indices.filter { groups[it] == g }
                            if (members.isEmpty()) continue
                            val lo = members.minOf { layout.x[it] }.toFloat()
                            val hi = members.maxOf { layout.x[it] }.toFloat()
                            val r0 = members.minOf { layout.rank[it] }
                            val r1 = members.maxOf { layout.rank[it] }
                            val at = Offset(px(slotW * lo + 2), px(rankTop(r0) - 22))
                            val size = Size(px(slotW * (hi + 1 - lo) - 4), px(rankTop(r1) - rankTop(r0) + nodeH + 30))
                            drawRoundRect(look.fg.copy(alpha = if (look.dark) 0.022f else 0.03f), at, size, CornerRadius(px(10f)))
                            drawRoundRect(look.hairline, at, size, CornerRadius(px(10f)), style = Stroke(px(1f)))
                        }
                        pairs.forEachIndexed { e, (from, to) ->
                            // The picked node's edges light up in its tone (or ink, untoned).
                            val color = if (linked(e)) lit else if (picked != null) edgeColor.copy(alpha = edgeColor.alpha * 0.45f) else edgeColor
                            val path = Path()
                            val tip: Offset
                            val dir: Offset
                            if (layout.back[e] || layout.rank[to] <= layout.rank[from]) {
                                // Back up the ranks: out of the source's right side and round into the target's.
                                val s = Offset(cx(from) + px(nodeW / 2), px(rankTop(layout.rank[from]) + nodeH / 2))
                                val t = Offset(cx(to) + px(nodeW / 2 + 2), px(rankTop(layout.rank[to]) + nodeH / 2))
                                path.moveTo(s.x, s.y)
                                path.cubicTo(s.x + px(26f), s.y, t.x + px(26f), t.y, t.x, t.y)
                                tip = t
                                dir = Offset(-1f, 0f)
                            } else {
                                // Down through each rank it crosses, in its own slot there.
                                val way = mutableListOf(Offset(cx(from), px(rankTop(layout.rank[from]) + nodeH)))
                                for ((r, x) in layout.routes[e]) {
                                    way.add(Offset(px(slotW * (x.toFloat() + 0.5f)), px(rankTop(r))))
                                    way.add(Offset(px(slotW * (x.toFloat() + 0.5f)), px(rankTop(r) + nodeH)))
                                }
                                val t = Offset(cx(to), px(rankTop(layout.rank[to]) - 2))
                                way.add(t)
                                path.moveTo(way[0].x, way[0].y)
                                for (i in 0 until way.size - 1) {
                                    val a = way[i]
                                    val b = way[i + 1]
                                    if (i % 2 == 1) {
                                        path.lineTo(b.x, b.y)
                                    } else {
                                        val dy = (b.y - a.y) / 2
                                        path.cubicTo(a.x, a.y + dy, b.x, b.y - dy, b.x, b.y)
                                    }
                                }
                                tip = t
                                dir = Offset(0f, 1f)
                            }
                            drawPath(path, color, style = Stroke(px(if (linked(e)) 1.75f else 1.25f), cap = StrokeCap.Round))
                            // The arrowhead, pointing along the curve's end.
                            val l = px(6.5f)
                            val hw = px(3.6f)
                            val base = Offset(tip.x - dir.x * l, tip.y - dir.y * l)
                            val head = Path().apply {
                                moveTo(tip.x, tip.y)
                                lineTo(base.x - dir.y * hw, base.y + dir.x * hw)
                                lineTo(base.x + dir.y * hw, base.y - dir.x * hw)
                                close()
                            }
                            drawPath(head, color)
                        }
                    }
                    for (g in names.indices) {
                        if (!boxed[g]) continue
                        val members = nodes.indices.filter { groups[it] == g }
                        val r0 = members.minOfOrNull { layout.rank[it] } ?: continue
                        val x = slotW * members.minOf { layout.x[it] }.toFloat() + 12
                        Text(names[g], style = vizStyle(11f, look.muted, FontWeight.Medium), softWrap = false, modifier = Modifier.offset(x.dp, (rankTop(r0) - 19).dp))
                    }
                    for (v in nodes.indices) {
                        val node = nodes[v]
                        val toned = node.tone != null
                        val on = picked == v
                        val tag = groups[v]?.let { if (boxed[it] || nodeW < 170) null else names[it] }
                        val shape = RoundedCornerShape(8.dp)
                        val rank = layout.rank[v]
                        Row(
                            Modifier.offset((slotW * (layout.x[v].toFloat() + 0.5f) - nodeW / 2).dp, rankTop(rank).dp)
                                .size(nodeW.dp, nodeH.dp)
                                .alpha(vizArrive(ctx.enter, rank, layout.ranks) * if (near(v)) 1f else 0.4f)
                                .vizShadow(if (look.dark) 0.35f else 0.06f, 1.5f.dp, 1.dp, 8.dp).background(look.popover, shape)
                                .border(1.dp, if (on) colors[v].copy(alpha = 0.8f) else look.fg.copy(alpha = if (look.dark) 0.13f else 0.12f), shape)
                                .drawBehind {
                                    if (toned) {
                                        drawRoundRect(colors[v], Offset(4.dp.toPx(), 8.dp.toPx()), Size(3.dp.toPx(), size.height - 16.dp.toPx()), CornerRadius(1.5f.dp.toPx()))
                                    }
                                }
                                .vizTap { ctx.pick(v) }
                                .semantics(mergeDescendants = true) {}
                                .padding(start = if (toned) 13.dp else 10.dp, end = 8.dp),
                            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(1.dp)) {
                                VizText(node.label, vizStyle(12.5f, look.fg, FontWeight.Medium), onTap = { ctx.pick(v) })
                                if (details) Text(node.detail ?: "", style = vizStyle(11f, look.muted), maxLines = 1, overflow = TextOverflow.Ellipsis)
                            }
                            if (tag != null) Text(tag, style = vizStyle(10f, look.muted), maxLines = 1)
                        }
                    }
                    edges.forEachIndexed { e, edge ->
                        val (from, to) = pairs[e]
                        val label = edge.label
                        if (label != null && layout.rank[to] > layout.rank[from]) {
                            // Halfway down its first stretch, just under the source.
                            val next = layout.routes[e].firstOrNull()?.second ?: layout.x[to]
                            val mid = slotW * ((layout.x[from] + next).toFloat() / 2 + 0.5f)
                            Box(
                                Modifier.offset((mid - 70).dp, (rankTop(layout.rank[from]) + nodeH + gap / 2 - 9.5f).dp).width(140.dp).alpha(ctx.enter),
                                contentAlignment = Alignment.Center,
                            ) {
                                Box(
                                    Modifier.height(19.dp).background(look.popover, CircleShape).border(1.dp, look.hairline, CircleShape).padding(horizontal = 6.dp),
                                    contentAlignment = Alignment.Center,
                                ) {
                                    Text(label, style = vizStyle(11f, if (linked(e)) look.fg else look.muted), maxLines = 1, overflow = TextOverflow.Ellipsis)
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

// Layers

private const val COLUMN = 116f

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun VizLayers(layers: List<VizLayer>, ctx: VizContext) {
    val look = ctx.look
    val colors = layers.indices.map { if (layers[it].tone != null) look.tone(layers[it].tone) else look.series(it) }
    // Where each layer's row sits, for its slab beside it.
    val middles = remember { mutableStateMapOf<Int, Float>() }
    var top by remember { mutableStateOf(0f) }
    VizInset(look, padding = PaddingValues(10.dp)) {
        Box(Modifier.fillMaxWidth().onGloballyPositioned { top = it.positionInRoot().y }) {
            Canvas(Modifier.matchParentSize()) {
                slabs(middles, colors, layers.map { it.items.size }, ctx.selected, ctx.enter, look)
            }
            Column(Modifier.padding(start = COLUMN.dp, top = 22.dp, bottom = 22.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                layers.forEachIndexed { i, layer ->
                    val on = ctx.selected == i
                    val shape = RoundedCornerShape(8.dp)
                    Column(
                        Modifier.fillMaxWidth()
                            .onGloballyPositioned { middles[i] = it.positionInRoot().y - top + it.size.height / 2f }
                            .alpha(max(ctx.presence(i), 0.45f) * (0.3f + 0.7f * vizArrive(ctx.enter, layers.size - 1 - i, layers.size)))
                            .clip(shape).background(if (on) look.fg.copy(alpha = 0.035f) else Color.Transparent)
                            .border(1.dp, if (on) colors[i].copy(alpha = 0.45f) else Color.Transparent, shape)
                            .vizTap { ctx.pick(i) }.semantics(mergeDescendants = true) {}
                            .padding(horizontal = 11.dp, vertical = 9.dp),
                        verticalArrangement = Arrangement.spacedBy(5.dp),
                    ) {
                        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            Text((i + 1).toString().padStart(2, '0'), style = vizStyle(10.5f, look.muted, mono = true))
                            VizText(layer.label, vizStyle(13.5f, look.fg, FontWeight.SemiBold), onTap = { ctx.pick(i) })
                        }
                        // The iPhone's 1.5 points between its lines.
                        layer.detail?.let {
                            val apart = with(LocalDensity.current) { (12f * 1.2f + 1.5f).dp.toSp() }
                            VizText(it, vizStyle(12f, look.muted).copy(lineHeight = apart), Modifier.betweenLines(1.5f.dp), maxLines = Int.MAX_VALUE)
                        }
                        if (layer.items.isNotEmpty()) {
                            FlowRow(horizontalArrangement = Arrangement.spacedBy(4.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                for (item in layer.items) {
                                    val chip = RoundedCornerShape(5.dp)
                                    Box(
                                        Modifier.height(20.dp).background(look.fg.copy(alpha = 0.03f), chip).border(1.dp, look.hairline, chip).padding(horizontal = 6.dp),
                                        contentAlignment = Alignment.Center,
                                    ) { Text(item, style = vizStyle(11f, look.fg.copy(alpha = 0.82f)), maxLines = 1, overflow = TextOverflow.Ellipsis) }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/**
 * The exploded stack beside the layers' rows: each a slab seen from above at an angle, its items as
 * blocks on its face, a leader across to its row. It builds itself bottom first, as a cairn does.
 */
private fun DrawScope.slabs(
    middles: Map<Int, Float>,
    colors: List<Color>,
    items: List<Int>,
    picked: Int?,
    enter: Float,
    look: VizLook,
) {
    fun px(v: Float) = v.dp.toPx()
    val n = colors.size
    val column = px(COLUMN)
    val pw = column * 0.8f
    val ph = pw * 0.44f
    val cx = column * 0.45f
    val thick = px(6f)
    for (i in n - 1 downTo 0) {
        val middle = middles[i] ?: continue
        val on = picked == i
        val k = vizArrive(enter, n - 1 - i, n)
        val cy = middle - (1 - k) * px(28f) - (if (on) px(9f) else 0f)
        val alpha = k * (if (picked != null && !on) 0.4f else 1f)
        if (alpha <= 0) continue
        val color = colors[i]
        val l = Offset(cx - pw / 2, cy)
        val t = Offset(cx, cy - ph / 2)
        val r = Offset(cx + pw / 2, cy)
        val b = Offset(cx, cy + ph / 2)
        fun down(p: Offset) = Offset(p.x, p.y + thick)
        fun poly(points: List<Offset>, fill: Color, a: Float) {
            val path = Path().apply {
                moveTo(points[0].x, points[0].y)
                for (p in points.drop(1)) lineTo(p.x, p.y)
                close()
            }
            // Over the opaque surface, so a slab hides what's behind it.
            drawPath(path, look.gap.copy(alpha = alpha))
            drawPath(path, fill.copy(alpha = fill.alpha * a * alpha))
        }
        fun line(points: List<Offset>, tint: Color, width: Float) {
            val path = Path().apply {
                moveTo(points[0].x, points[0].y)
                for (p in points.drop(1)) lineTo(p.x, p.y)
            }
            drawPath(path, tint, style = Stroke(width))
        }
        // The slab's two visible sides, then its face.
        poly(listOf(l, b, down(b), down(l)), color, if (look.dark) 0.42f else 0.5f)
        poly(listOf(b, r, down(r), down(b)), color, if (look.dark) 0.3f else 0.38f)
        poly(listOf(l, t, r, b), color, if (on) 0.34f else if (look.dark) 0.2f else 0.16f)
        // Its rim: the back edges catch the light, the front ones the tone.
        line(listOf(l, t, r), look.fg.copy(alpha = (if (look.dark) 0.22f else 0.18f) * alpha), px(1f))
        line(listOf(l, b, r), color.copy(alpha = (if (on) 1f else 0.75f) * alpha), px(if (on) 1.5f else 1f))
        // What it holds, as blocks on its face.
        val count = min(items[i], 8)
        if (count > 0) {
            val cols = ceil(sqrt(count.toDouble())).toInt()
            val lines = (count + cols - 1) / cols
            fun on(u: Float, v: Float) = Offset(l.x + (t.x - l.x) * u + (b.x - l.x) * v, l.y + (t.y - l.y) * u + (b.y - l.y) * v)
            for (j in 0 until count) {
                val col = (j % cols).toFloat()
                val row = (j / cols).toFloat()
                val du = 0.64f / cols
                val dv = 0.64f / lines
                val u0 = 0.18f + col * du
                val v0 = 0.18f + row * dv
                val u1 = u0 + du * 0.7f
                val v1 = v0 + dv * 0.7f
                val quad = listOf(on(u0, v0), on(u1, v0), on(u1, v1), on(u0, v1))
                val raised = quad.map { Offset(it.x, it.y - px(2.5f)) }
                poly(listOf(quad[3], quad[2], quad[1], raised[1], raised[2], raised[3]), color, 0.55f)
                poly(raised, color, if (look.dark) 0.75f else 0.62f)
            }
        }
        // A leader from its right corner across to its row.
        if (column > r.x + px(6f)) {
            drawRect(
                if (on) color.copy(alpha = 0.7f) else look.fg.copy(alpha = 0.18f * alpha),
                Offset(r.x + px(4f), cy - px(0.5f)), Size(column - r.x - px(4f), px(1f)),
            )
            drawCircle(color.copy(alpha = alpha), px(2f), Offset(r.x + px(2f), cy))
        }
    }
}
