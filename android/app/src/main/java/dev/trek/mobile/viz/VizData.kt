package dev.trek.mobile.viz

import java.math.BigDecimal
import java.math.MathContext
import java.math.RoundingMode
import kotlin.math.abs
import kotlin.math.floor
import kotlin.math.log10
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.round

// What the visualizations draw with besides their marks: numbers as the computer writes them, the
// table behind every chart (the Data view, and what the copy actions copy), and the geometry the
// computer lays them out with (nice scales, squarified treemaps, layered flows, timeline lanes).
// Trek on iPhone's VisualizationData.swift.

object VizFormat {
    /** `%.[decimals]f` as C rounds it: from the number's exact binary value, halves to even. */
    fun fixed(value: Double, decimals: Int): String {
        val s = BigDecimal(value).setScale(decimals, RoundingMode.HALF_EVEN).toPlainString()
        // C keeps the sign of a number that rounds to nothing.
        return if (value < 0 && !s.startsWith("-")) "-$s" else s
    }

    /** A number for reading: grouped thousands, compact from ten thousand, at most two decimals. */
    fun number(value: Double): String {
        val a = abs(value)
        fun compact(div: Double, suffix: String): String {
            val v = value / div
            val s = if (round(v * 10) % 10 == 0.0) fixed(v, 0) else fixed(v, 1)
            return s + suffix
        }
        if (a >= 1e12) return compact(1e12, "T")
        if (a >= 1e9) return compact(1e9, "B")
        if (a >= 1e6) return compact(1e6, "M")
        if (a >= 1e4) return compact(1e3, "K")
        // Too small for two decimals: its own first two digits, so it never reads as zero.
        if (a > 0 && a < 1e-6) {
            val two = BigDecimal(value).round(MathContext(2, RoundingMode.HALF_EVEN))
            val exponent = two.precision() - 1 - two.scale()
            val mantissa = two.movePointLeft(exponent).setScale(1, RoundingMode.HALF_EVEN).toPlainString().removeSuffix(".0")
            return "${mantissa}e$exponent"
        }
        if (a > 0 && a < 0.01) {
            return fixed(value, 1 - floor(log10(a)).toInt()).trimEnd('0')
        }
        val decimals = if (abs(value % 1) < 1e-9) 0 else if (abs((value * 10) % 1) < 1e-9) 1 else 2
        return group(fixed(value, decimals))
    }

    /** A number exactly as given, thousands grouped: for tables, where figures are looked up. */
    fun exact(value: Double): String {
        if (abs(value % 1) < 1e-9 && abs(value) < 1e15) return group(fixed(value, 0))
        val text = plain(value)
        return if ('e' in text) text else group(text)
    }

    /** A number's shortest form, as Swift prints it: an exponent only when very small or large. */
    fun plain(value: Double): String {
        if (value == 0.0) return if (1 / value < 0) "-0.0" else "0.0"
        val a = abs(value)
        val shortest = BigDecimal(value.toString()).stripTrailingZeros()
        if (a < 1e-4 || a >= 9.007199254740992E15) {
            val exponent = shortest.precision() - 1 - shortest.scale()
            val mantissa = shortest.movePointLeft(exponent).toPlainString()
            val sign = if (exponent < 0) "-" else "+"
            return "${mantissa}e$sign${abs(exponent).toString().padStart(2, '0')}"
        }
        val s = shortest.toPlainString()
        return if ('.' in s) s else "$s.0"
    }

    /** A tick label: as many decimals as the step needs, and no more. */
    fun tick(value: Double, step: Double): String {
        if (abs(value) >= 1e4 || (step > 0 && step < 1e-5)) return number(value)
        val decimals = (0 until 6).firstOrNull { abs((step * 10.0.pow(it)) % 1) < 1e-6 } ?: 6
        return group(fixed(value, decimals))
    }

    fun group(s: String): String {
        val sign = if (s.startsWith("-")) "-" else ""
        val rest = s.removePrefix("-")
        val dot = rest.indexOf('.')
        val int = if (dot < 0) rest else rest.substring(0, dot)
        val out = StringBuilder()
        for ((i, c) in int.withIndex()) {
            if (i > 0 && (int.length - i) % 3 == 0) out.append(',')
            out.append(c)
        }
        return if (dot < 0) "$sign$out" else "$sign$out.${rest.substring(dot + 1)}"
    }

    /** [text] with its unit: currency before, a percent sign tight after, anything else spaced. */
    fun withUnit(text: String, unit: String?): String = when (unit) {
        null -> text
        "$", "€", "£", "¥" -> if (text.startsWith("-")) "-$unit${text.drop(1)}" else "$unit$text"
        "%" -> "$text%"
        else -> "$text $unit"
    }

    /** A share of a whole: "25.4%". */
    fun share(part: Double, total: Double, decimals: Int = 1): String {
        val v = if (total > 0) part / total * 100 else 0.0
        return (if (v.isFinite()) fixed(v, decimals) else "0") + "%"
    }
}

// The table behind every chart

data class VizDataTable(val columns: List<String>, val rows: List<List<VizCell>>) {
    val markdown: String
        get() {
            fun escape(s: String) = s.replace("|", "\\|")
            val out = StringBuilder("| " + columns.joinToString(" | ", transform = ::escape) + " |\n")
            val numeric = columns.indices.map { c -> rows.all { it.getOrNull(c) is VizCell.Number } }
            out.append("| " + numeric.joinToString(" | ") { if (it) "---:" else "---" } + " |\n")
            for (row in rows) out.append("| " + row.joinToString(" | ") { escape(text(it)) } + " |\n")
            return out.toString()
        }

    val csv: String
        get() {
            fun field(s: String) = if (s.any { it == ',' || it == '"' || it == '\n' || it == '\r' }) "\"${s.replace("\"", "\"\"")}\"" else s
            val out = StringBuilder(columns.joinToString(",", transform = ::field) + "\n")
            for (row in rows) out.append(row.joinToString(",") { field(text(it)) } + "\n")
            return out.toString()
        }

    companion object {
        /** What a table shows for a value that isn't there. */
        const val NONE = "—"

        fun text(cell: VizCell): String = when (cell) {
            is VizCell.Number ->
                if (cell.value % 1 == 0.0 && abs(cell.value) < 1e15) VizFormat.fixed(cell.value, 0) else VizFormat.plain(cell.value)
            is VizCell.Text -> cell.value
        }

        /** The values behind [viz], for every type that has values (a mockup has none). */
        fun of(viz: Visualization): VizDataTable? {
            fun time(t: VizTime): VizCell = when (t) {
                is VizTime.Number -> VizCell.Number(t.value)
                is VizTime.Tick -> VizCell.Text(t.value)
            }
            fun value(v: Double?): VizCell = if (v == null) VizCell.Text(NONE) else VizCell.Number(v)
            fun text(s: String): VizCell = VizCell.Text(s)
            return when (val c = viz.content) {
                is VizContent.Bar -> VizDataTable(
                    listOf(c.yLabel ?: "Label", c.xLabel ?: "Value"),
                    c.bars.map { listOf(text(it.label), VizCell.Number(it.value)) },
                )
                is VizContent.Line -> VizDataTable(
                    listOf(c.xLabel ?: "") + c.series.map { it.label },
                    c.xLabels.indices.map { i -> listOf(text(c.xLabels[i])) + c.series.map { value(it.values.getOrNull(i)) } },
                )
                is VizContent.Donut -> {
                    val total = c.parts.sumOf { it.value }
                    VizDataTable(
                        listOf("Part", "Value", "Share"),
                        c.parts.map { listOf(text(it.label), VizCell.Number(it.value), text(VizFormat.share(it.value, total))) },
                    )
                }
                is VizContent.Stats -> VizDataTable(
                    listOf("Figure", "Value", "Change"),
                    c.tiles.map { listOf(text(it.label), text(it.value), text(it.delta ?: "")) },
                )
                is VizContent.Table -> VizDataTable(c.columns, c.rows.map { it.cells })
                is VizContent.Heatmap -> VizDataTable(
                    listOf("") + c.xLabels,
                    c.yLabels.zip(c.values).map { (y, row) -> listOf(text(y)) + row.map(::value) },
                )
                is VizContent.Treemap -> {
                    val total = c.items.sumOf { it.value }
                    VizDataTable(
                        listOf("Item", "Weight", "Share"),
                        c.items.map { listOf(text(it.label), VizCell.Number(it.value), text(VizFormat.share(it.value, total))) },
                    )
                }
                is VizContent.Timeline -> {
                    val lanes = c.events.any { it.lane != null }
                    VizDataTable(
                        listOf("Event") + (if (lanes) listOf("Lane") else emptyList()) + listOf("Start", "End"),
                        c.events.map { e ->
                            listOf(text(e.label)) + (if (lanes) listOf(text(e.lane ?: "")) else emptyList()) +
                                listOf(time(e.start), e.end?.let(::time) ?: text(NONE))
                        },
                    )
                }
                is VizContent.Flow -> {
                    val labels = HashMap<String, String>()
                    for (n in c.nodes) labels.putIfAbsent(n.id, n.label)
                    val grouped = c.nodes.any { it.group != null }
                    VizDataTable(
                        listOf("Step") + (if (grouped) listOf("Group") else emptyList()) + listOf("Leads to", "Detail"),
                        c.nodes.map { n ->
                            val next = c.edges.filter { it.from == n.id }.joinToString(", ") { e ->
                                val to = labels[e.to] ?: ""
                                if (e.label == null) to else "$to (${e.label})"
                            }
                            listOf(text(n.label)) + (if (grouped) listOf(text(n.group ?: "")) else emptyList()) +
                                listOf(text(next), text(n.detail ?: ""))
                        },
                    )
                }
                is VizContent.Layers -> VizDataTable(
                    listOf("Layer", "Detail", "Contains"),
                    c.layers.map { listOf(text(it.label), text(it.detail ?: ""), text(it.items.joinToString(", "))) },
                )
                is VizContent.Mockup, is VizContent.Plain -> null
            }
        }
    }
}

/** A text equivalent for TalkBack: the values too, so nothing is told by colour alone. */
val Visualization.accessibleDescription: String
    get() {
        val said = listOf(title, if (summary == title) "" else summary).filter { it.isNotEmpty() }.joinToString(". ")
        val out = StringBuilder("Visualization: ${said.ifEmpty { content.typeName }}")
        fun push(s: String) {
            if (out.length < 4096) out.append("; ").append(s)
        }
        when (val c = content) {
            is VizContent.Plain -> push(c.text)
            is VizContent.Mockup -> {
                fun visit(nodes: List<MockNode>) {
                    for (n in nodes) {
                        n.device?.let { push("${it.wire} frame") }
                        n.text?.let(::push)
                        n.value?.let(::push)
                        visit(n.children)
                    }
                }
                visit(c.nodes)
            }
            is VizContent.Flow -> {
                val labels = HashMap<String, String>()
                for (n in c.nodes) labels.putIfAbsent(n.id, n.label)
                for (n in c.nodes) {
                    push(n.label + (n.group?.let { " ($it)" } ?: "") + (n.detail?.let { ": $it" } ?: ""))
                }
                for (e in c.edges) push("${labels[e.from] ?: ""} to ${labels[e.to] ?: ""}" + (e.label?.let { " ($it)" } ?: ""))
            }
            else -> VizDataTable.of(this)?.let { data ->
                for (row in data.rows) {
                    push(
                        row.zip(data.columns).joinToString(", ") { (cell, column) ->
                            val value = when (cell) {
                                is VizCell.Number -> VizFormat.number(cell.value)
                                is VizCell.Text -> cell.value
                            }
                            if (column.isEmpty()) value else "$column $value"
                        },
                    )
                }
            }
        }
        return out.toString().take(4096)
    }

// Geometry

/** A linear axis rounded out to "nice" 1-2-5 steps. */
data class VizScale(val lo: Double, val hi: Double, val step: Double) {
    val ticks: List<Double>
        get() {
            val n = round((hi - lo) / step)
            return (0..(if (n > 0) min(n, 64.0).toInt() else 0)).map { i ->
                val v = lo + i * step
                if (abs(v) < step * 1e-9) 0.0 else v
            }
        }

    /** Where [value] falls on the axis, 0 at [lo] to 1 at [hi]. */
    fun frac(value: Double): Double = if (hi > lo) (value - lo) / (hi - lo) else 0.0

    companion object {
        /**
         * Under it a number is drawn as zero: a tick's step, or one over the range, would be too
         * small or too large to hold.
         */
        const val LEAST = 1e-290

        /**
         * `a...b` widened to whole steps of about [target] ticks. A flat range still gets an axis:
         * around zero when it is zero, else from zero to it.
         */
        fun nice(a: Double, b: Double, target: Int): VizScale {
            var lo = min(a, b)
            var hi = max(a, b)
            val most = max(abs(lo), abs(hi))
            if (most < LEAST) {
                lo = 0.0
                hi = 1.0
            } else if (hi - lo <= most * 1e-14) {
                if (hi > 0) lo = 0.0 else hi = 0.0
            }
            val step = niceRound((hi - lo) / max(target, 1))
            return VizScale(floor(lo / step) * step, kotlin.math.ceil(hi / step) * step, step)
        }

        private fun niceRound(raw: Double): Double {
            if (!raw.isFinite() || raw <= 0) return 1.0
            val magnitude = 10.0.pow(floor(log10(raw)))
            val n = raw / magnitude
            val step = (if (n < 1.5) 1.0 else if (n < 3) 2.0 else if (n < 7) 5.0 else 10.0) * magnitude
            // A number so small that its power of ten is zero still gets an axis.
            return if (step.isFinite() && step > 0) step else 1.0
        }
    }
}

/** A tile of a treemap. */
data class VizRect(val x: Float, val y: Float, val width: Float, val height: Float) {
    val midX: Float get() = x + width / 2
    val midY: Float get() = y + height / 2
}

object VizLayout {
    /**
     * Squarified treemap (Bruls, Huizing & van Wijk): tiles of area proportional to [weights]
     * filling [width] by [height], as close to square as the order allows. In input order.
     */
    fun squarify(weights: List<Double>, width: Float, height: Float): List<VizRect> {
        val out = MutableList(weights.size) { VizRect(0f, 0f, 0f, 0f) }
        val total = weights.filter { it > 0 }.sum()
        if (!(total > 0 && width > 0 && height > 0)) return out
        val whole = width.toDouble() * height
        val order = weights.indices.filter { weights[it] > 0 }.sortedWith(compareByDescending<Int> { weights[it] }.thenBy { it })
        fun area(i: Int): Double = weights[i] / total * whole
        fun worst(row: List<Int>, side: Double): Double {
            val sum = row.sumOf(::area)
            val lo = row.minOf(::area)
            val hi = row.maxOf(::area)
            val s2 = sum * sum
            val side2 = side * side
            return max(side2 * hi / s2, s2 / (side2 * max(lo, 1e-9)))
        }
        var x = 0.0
        var y = 0.0
        var w = width.toDouble()
        var h = height.toDouble()
        fun place(row: List<Int>) {
            val sum = row.sumOf(::area)
            if (w >= h) {
                // A column down the left edge.
                val thick = if (h > 0) sum / h else 0.0
                var at = y
                for (i in row) {
                    val tall = if (thick > 0) area(i) / thick else 0.0
                    out[i] = VizRect(x.toFloat(), at.toFloat(), thick.toFloat(), tall.toFloat())
                    at += tall
                }
                x += thick
                w = max(w - thick, 0.0)
            } else {
                // A row along the top edge.
                val thick = if (w > 0) sum / w else 0.0
                var at = x
                for (i in row) {
                    val wide = if (thick > 0) area(i) / thick else 0.0
                    out[i] = VizRect(at.toFloat(), y.toFloat(), wide.toFloat(), thick.toFloat())
                    at += wide
                }
                y += thick
                h = max(h - thick, 0.0)
            }
        }
        var row = mutableListOf<Int>()
        for (i in order) {
            val side = min(w, h)
            if (row.isEmpty() || worst(row + i, side) <= worst(row, side)) {
                row.add(i)
            } else {
                place(row)
                row = mutableListOf(i)
            }
        }
        if (row.isNotEmpty()) place(row)
        return out
    }

    /** A layered (Sugiyama-style) layout of a directed graph, ranks running top to bottom. */
    class Flow(
        /** Each node's rank (row), 0 at the top. */
        val rank: IntArray,
        /** Each node's centre across, in slots (0 is the middle of the first slot). */
        val x: DoubleArray,
        /** Slots across: the widest rank. */
        val slots: Int,
        val ranks: Int,
        /** Edges that point back up a rank (a cycle): drawn around the side. */
        val back: BooleanArray,
        /** Where each edge crosses the ranks between its ends: (rank, x in slots), top down. */
        val routes: List<List<Pair<Int, Double>>>,
    )

    /**
     * The computer's flow layout: rank by longest path from the sources (cycles broken where a
     * depth-first walk meets them), order each rank by group then by the barycentre of its
     * neighbours, and place nodes over their parents where the order allows.
     */
    fun flow(n: Int, edges: List<Pair<Int, Int>>, inGroups: List<Int?>): Flow {
        val back = BooleanArray(edges.size)
        val state = IntArray(n)
        val out = (0 until n).map { v -> edges.indices.filter { edges[it].first == v }.map { it to edges[it].second } }
        for (root in 0 until n) {
            if (state[root] != 0) continue
            val stack = mutableListOf(intArrayOf(root, 0))
            state[root] = 1
            while (stack.isNotEmpty()) {
                val top = stack.last()
                val (v, next) = top[0] to top[1]
                if (next < out[v].size) {
                    top[1] += 1
                    val (edge, w) = out[v][next]
                    when (state[w]) {
                        0 -> {
                            state[w] = 1
                            stack.add(intArrayOf(w, 0))
                        }
                        1 -> back[edge] = true
                    }
                } else {
                    state[v] = 2
                    stack.removeAt(stack.lastIndex)
                }
            }
        }
        var forward = edges.filterIndexed { i, _ -> !back[i] }
        // Longest path: relax in topological order (Kahn's).
        val indegree = IntArray(n)
        for ((_, to) in forward) indegree[to] += 1
        val queue = (0 until n).filter { indegree[it] == 0 }.toMutableList()
        val rank = MutableList(n) { 0 }
        var head = 0
        while (head < queue.size) {
            val v = queue[head++]
            for ((from, to) in forward) {
                if (from != v) continue
                rank[to] = max(rank[to], rank[from] + 1)
                indegree[to] -= 1
                if (indegree[to] == 0) queue.add(to)
            }
        }
        val ranks = (rank.maxOrNull() ?: -1) + 1
        // An edge across several ranks passes through a virtual node in each rank between.
        val groups: MutableList<Int?> = MutableList(n) { inGroups.getOrNull(it) }
        val chains = List(edges.size) { mutableListOf<Int>() }
        val through = mutableListOf<Pair<Int, Int>>()
        for ((e, edge) in edges.withIndex()) {
            if (back[e]) continue
            val (from, to) = edge
            var prev = from
            for (r in (rank[from] + 1) until rank[to]) {
                val v = rank.size
                rank.add(r)
                groups.add(groups[from])
                chains[e].add(v)
                through.add(prev to v)
                prev = v
            }
            through.add(prev to to)
        }
        forward = through
        val all = rank.size
        val rows = MutableList(max(ranks, 0)) { mutableListOf<Int>() }
        for (v in 0 until all) rows[rank[v]].add(v)
        fun groupKey(v: Int): Int = groups[v] ?: Int.MAX_VALUE
        // Kotlin's sort keeps equal ones in order.
        for (r in rows.indices) rows[r] = rows[r].sortedBy(::groupKey).toMutableList()
        fun position(): DoubleArray {
            val pos = DoubleArray(all)
            for (row in rows) for ((i, v) in row.withIndex()) pos[v] = i - (row.size - 1) / 2.0
            return pos
        }
        // A few sweeps down and up: by group, then the mean position of the neighbours just placed.
        for (sweep in 0 until 4) {
            val pos = position()
            val down = sweep % 2 == 0
            val order = if (down) (1 until max(ranks, 1)).toList() else (0 until max(ranks - 1, 0)).reversed().toList()
            for (r in order) {
                val bary = rows[r].associateWith { v ->
                    val near = forward.mapNotNull { (a, b) ->
                        if (down && b == v) pos[a] else if (!down && a == v) pos[b] else null
                    }
                    if (near.isEmpty()) pos[v] else near.sum() / near.size
                }
                rows[r] = rows[r].sortedWith(compareBy<Int> { groupKey(it) }.thenBy { bary.getValue(it) }).toMutableList()
                for ((i, v) in rows[r].withIndex()) pos[v] = i - (rows[r].size - 1) / 2.0
            }
        }
        // Coordinates in slots: each rank over the mean of its parents, a slot apart.
        val slots = max(rows.maxOfOrNull { it.size } ?: 1, 1)
        val maxX = (slots - 1).toDouble()
        val x = DoubleArray(all)
        fun settle(want: List<Double>): DoubleArray {
            val at = want.toDoubleArray()
            for (i in at.indices) {
                at[i] = min(max(at[i], 0.0), maxX)
                if (i > 0) at[i] = max(at[i], at[i - 1] + 1)
            }
            for (i in at.indices.reversed()) at[i] = min(at[i], if (i + 1 < at.size) at[i + 1] - 1 else maxX)
            return at
        }
        for ((r, row) in rows.withIndex()) {
            val want = row.mapIndexed { i, v ->
                val parents = forward.filter { it.second == v && rank[it.first] < r }.map { x[it.first] }
                if (parents.isEmpty()) i + (slots - row.size) / 2.0 else parents.sum() / parents.size
            }
            val at = settle(want)
            for ((i, v) in row.withIndex()) x[v] = at[i]
        }
        // Then once back up: a parent moves toward the middle of its children where it can.
        for (row in rows.asReversed()) {
            val want = row.map { v ->
                val kids = forward.filter { it.first == v }.map { x[it.second] }
                if (kids.isEmpty()) x[v] else (x[v] + kids.sum() / kids.size) / 2
            }
            val at = settle(want)
            for ((i, v) in row.withIndex()) x[v] = at[i]
        }
        val routes = chains.map { chain -> chain.map { rank[it] to x[it] } }
        return Flow(rank.take(n).toIntArray(), x.copyOf(n), slots, max(ranks, 1), back, routes)
    }

    /**
     * Rows for spans `(start, end)` so none overlap within a row: each takes the first row free by
     * its start. [gap] keeps touching spans apart.
     */
    fun pack(spans: List<Pair<Double, Double>>, gap: Double): IntArray {
        val order = spans.indices.sortedWith(compareBy<Int> { spans[it].first }.thenBy { it })
        val ends = mutableListOf<Double>()
        val row = IntArray(spans.size)
        for (i in order) {
            val (start, end) = spans[i]
            val r = ends.indexOfFirst { it + gap <= start }
            if (r >= 0) {
                ends[r] = end
                row[i] = r
            } else {
                row[i] = ends.size
                ends.add(end)
            }
        }
        return row
    }
}
