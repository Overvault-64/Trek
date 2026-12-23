package dev.trek.mobile.viz

// Native visualizations in agent answers: strict JSON in a fenced `trek-viz` block. This mirrors
// `trek_core::visualization` (the schema, its limits, its error wording and the reading of a block
// still being written). What the strict reader refuses still draws: `VizRead` sees to that.

enum class VizTone {
    Neutral, Accent, Positive, Warning, Negative, Info;

    val wire: String get() = name.lowercase()
}

/** A labelled number: a bar, a donut's part, a treemap's item (its weight). */
data class VizMark(val label: String, val value: Double, val tone: VizTone? = null)

/** A null value: a point with no value, drawn as a gap. */
data class VizSeries(val label: String, val values: List<Double?>, val tone: VizTone? = null)

/** [value] comes already formatted by the agent ("1,284", "99.94%"). */
data class VizTile(
    val label: String,
    val value: String,
    val delta: String? = null,
    val trend: List<Double>? = null,
    val tone: VizTone? = null,
)

sealed interface VizCell {
    data class Number(val value: Double) : VizCell
    data class Text(val value: String) : VizCell
}

data class VizRow(val cells: List<VizCell>, val tone: VizTone? = null)

/** A position on a timeline: a number on a numeric axis, or one of its `ticks`. */
sealed interface VizTime {
    data class Number(val value: Double) : VizTime
    data class Tick(val value: String) : VizTime
}

/** A null [end]: a milestone. */
data class VizEvent(
    val label: String,
    val start: VizTime,
    val end: VizTime? = null,
    val lane: String? = null,
    val tone: VizTone? = null,
)

data class VizNode(
    val id: String,
    val label: String,
    val detail: String? = null,
    val tone: VizTone? = null,
    val group: String? = null,
)

data class VizEdge(val from: String, val to: String, val label: String? = null)

data class VizLayer(val label: String, val detail: String? = null, val items: List<String> = emptyList(), val tone: VizTone? = null)

enum class MockKind {
    Row, Column, Card, Text, Metric, Button, Badge, Divider, Input, Toggle, Progress, Avatar, Image, List, Tabs, Nav, Frame;

    val wire: String get() = name.lowercase()
    val isContainer: Boolean get() = this == Row || this == Column || this == Card || this == List || this == Tabs || this == Nav || this == Frame
}

enum class MockDevice {
    Phone, Browser, Window, Tablet;

    val wire: String get() = name.lowercase()
}

data class MockNode(
    val kind: MockKind,
    val text: String? = null,
    val value: String? = null,
    val tone: VizTone? = null,
    val device: MockDevice? = null,
    val children: List<MockNode> = emptyList(),
)

sealed interface VizContent {
    data class Bar(val bars: List<VizMark>, val xLabel: String? = null, val yLabel: String? = null, val unit: String? = null) : VizContent
    data class Line(
        val xLabels: List<String>,
        val series: List<VizSeries>,
        val area: Boolean = false,
        val xLabel: String? = null,
        val yLabel: String? = null,
        val unit: String? = null,
    ) : VizContent
    data class Donut(val parts: List<VizMark>, val unit: String? = null) : VizContent
    data class Stats(val tiles: List<VizTile>) : VizContent
    data class Table(val columns: List<String>, val rows: List<VizRow>) : VizContent

    /** A null value is a cell with none, drawn as a gap. */
    data class Heatmap(
        val xLabels: List<String>,
        val yLabels: List<String>,
        val values: List<List<Double?>>,
        val unit: String? = null,
    ) : VizContent
    data class Treemap(val items: List<VizMark>, val unit: String? = null) : VizContent
    data class Timeline(val events: List<VizEvent>, val ticks: List<String>? = null, val unit: String? = null) : VizContent
    data class Flow(val nodes: List<VizNode>, val edges: List<VizEdge>) : VizContent
    data class Layers(val layers: List<VizLayer>) : VizContent
    data class Mockup(val nodes: List<MockNode>) : VizContent

    /** What nothing could be read from, as it was written. Only `VizRead` makes one. */
    data class Plain(val text: String) : VizContent

    /** The wire name of its `type`. */
    val kind: String
        get() = when (this) {
            is Bar -> "bar"
            is Line -> "line"
            is Donut -> "donut"
            is Stats -> "stats"
            is Table -> "table"
            is Heatmap -> "heatmap"
            is Treemap -> "treemap"
            is Timeline -> "timeline"
            is Flow -> "flow"
            is Layers -> "layers"
            is Mockup -> "mockup"
            is Plain -> "text"
        }

    /** What a picture is called when its block gave it no title. */
    val typeName: String
        get() = when (this) {
            is Bar -> "Bar chart"
            is Line -> "Line chart"
            is Donut -> "Donut chart"
            is Stats -> "Figures"
            is Table -> "Table"
            is Heatmap -> "Heatmap"
            is Treemap -> "Treemap"
            is Timeline -> "Timeline"
            is Flow -> "Flow"
            is Layers -> "Layers"
            is Mockup -> "Mockup"
            is Plain -> "Text"
        }
}

/** [json]: the block as parsed, for copying it as JSON. It takes no part in equality. */
class Visualization(val title: String, val summary: String, val content: VizContent, val json: JsonValue) {
    val kind: String get() = content.kind

    /**
     * Identifies one visualization across re-parses and the deltas of its stream (its type and
     * title, both written before its marks), for its one-time entrance.
     */
    val ident: Int get() = 31 * kind.hashCode() + title.hashCode()

    override fun equals(other: Any?): Boolean =
        other is Visualization && title == other.title && summary == other.summary && content == other.content

    override fun hashCode(): Int = 31 * ident + content.hashCode()

    override fun toString(): String = "Visualization($title, $summary, $content)"
}

object VizSchema {
    const val VERSION = 1
    const val MAX_PAYLOAD_BYTES = 32 * 1024
    const val MAX_TEXT = 256
    const val MAX_MARKS = 128
    const val MAX_MOCK_DEPTH = 8
    const val MAX_ABS = 1_000_000_000_000_000.0
    const val MAX_SHORT = 48
    const val MAX_SERIES = 6
    const val MAX_PARTS = 12
    const val MAX_TILES = 24
    const val MAX_TREND = 256
    const val MAX_COLUMNS = 20
    const val MAX_ROWS = 100
    const val MAX_TABLE_CELLS = 1000
    const val MAX_EVENTS = 64
    const val MAX_FLOW_NODES = 40
    const val MAX_FLOW_EDGES = 80
    const val MAX_LAYERS = 12
    const val MAX_LAYER_ITEMS = 16
    const val MAX_TABS = 12

    /** A year of days on one line. */
    const val MAX_LINE_POINTS = 366
    const val MAX_HEAT_CELLS = 400

    /** A month of days across. */
    const val MAX_HEAT_COLUMNS = 31
    const val MAX_LANES = 24
    const val MAX_TICKS = 400
    val imageShapes = listOf("wide", "square", "tall")

    /** The top-level fields each type takes, in the order the agent instructions list the types. */
    val fields: Map<String, List<String>> = mapOf(
        "bar" to listOf("version", "title", "summary", "type", "bars", "x_label", "y_label", "unit"),
        "line" to listOf("version", "title", "summary", "type", "x_labels", "series", "area", "x_label", "y_label", "unit"),
        "donut" to listOf("version", "title", "summary", "type", "parts", "unit"),
        "stats" to listOf("version", "title", "summary", "type", "tiles"),
        "table" to listOf("version", "title", "summary", "type", "columns", "rows"),
        "heatmap" to listOf("version", "title", "summary", "type", "x_labels", "y_labels", "values", "unit"),
        "treemap" to listOf("version", "title", "summary", "type", "items", "unit"),
        "timeline" to listOf("version", "title", "summary", "type", "events", "ticks", "unit"),
        "flow" to listOf("version", "title", "summary", "type", "nodes", "edges"),
        "layers" to listOf("version", "title", "summary", "type", "layers"),
        "mockup" to listOf("version", "title", "summary", "type", "nodes"),
    )

    /** A progress node's `value` ("64", "64%") as a fraction, when it is one. */
    fun progressFraction(value: String): Double? {
        val s = value.trim().trimEnd('%').trim()
        // Only digits, a sign, a point and an exponent: Kotlin would also read "1d" or "0x1p3".
        if (!s.all { it.isDigit() || it in "+-.eE" }) return null
        val n = s.toDoubleOrNull() ?: return null
        return if (n.isFinite() && n in 0.0..100.0) n / 100 else null
    }
}
