package dev.trek.mobile.viz

object VizParse {
    /** Parse and validate a visualization's JSON (without its fence). Throws [VizError]. */
    fun parse(payload: String): Visualization {
        val bytes = payload.toByteArray(Charsets.UTF_8).size
        if (bytes > VizSchema.MAX_PAYLOAD_BYTES) throw VizError.TooLarge(bytes)
        val reader = JsonReader(payload)
        val root = reader.document()
        val viz = Decoder(reader.bytes).visualization(root)
        validate(viz)
        return viz
    }

    /**
     * What the forgiving reader made of a block (viz-read.js), which holds it to the schema's
     * limits itself: the same shapes, with gaps where there was no value.
     */
    fun salvaged(json: JsonValue): Visualization = Decoder(ByteArray(0), salvaged = true).visualization(JsonItem(json, 0))

    private class Fields(val map: Map<String, JsonItem>, /** Just past the object's closing brace. */ val end: Int)

    /**
     * Reads the schema's types out of JSON, failing as serde would and saying where.
     * [salvaged]: reading what `VizRead` made, not what an agent wrote. [at]: where every error is
     * said to be, when set: serde reads a flattened type out of the whole object, buffered, so its
     * errors point at the object's end.
     */
    private class Decoder(val bytes: ByteArray, val salvaged: Boolean = false, val at: Int? = null) {
        fun fail(message: String, offset: Int): VizError = VizError.Json("$message at ${JsonReader.place(bytes, at ?: offset)}")

        fun typeError(n: JsonItem, expected: String) = fail("invalid type: ${n.value.unexpected}, expected $expected", n.end)

        fun expectedList(names: List<String>): String = when (names.size) {
            0 -> "there are no fields"
            1 -> "`${names[0]}`"
            2 -> "`${names[0]}` or `${names[1]}`"
            else -> "one of " + names.joinToString(", ") { "`$it`" }
        }

        /** An object's members by key, refusing unknown ones ([deny]) and repeats. */
        fun fields(n: JsonItem, what: String, allowed: List<String>, deny: Boolean = true): Fields {
            val value = n.value as? JsonValue.Obj ?: throw typeError(n, what)
            val out = HashMap<String, JsonItem>()
            for (m in value.members) {
                if (deny && m.key !in allowed) throw fail("unknown field `${m.key}`, expected ${expectedList(allowed)}", m.keyEnd)
                if (m.key in allowed && m.key in out) throw fail("duplicate field `${m.key}`", m.keyEnd)
                out[m.key] = JsonItem(m.value, m.end)
            }
            return Fields(out, n.end)
        }

        fun required(f: Fields, key: String): JsonItem = f.map[key] ?: throw fail("missing field `$key`", f.end)

        fun string(n: JsonItem): String = (n.value as? JsonValue.Str)?.value ?: throw typeError(n, "a string")

        fun number(n: JsonItem): Double = (n.value as? JsonValue.Num)?.value ?: throw typeError(n, "f64")

        fun list(n: JsonItem): List<JsonItem> = (n.value as? JsonValue.Arr)?.items ?: throw typeError(n, "a sequence")

        fun <T> optional(f: Fields, key: String, read: (JsonItem) -> T): T? {
            val n = f.map[key] ?: return null
            return if (n.value == JsonValue.Null) null else read(n)
        }

        fun strings(n: JsonItem): List<String> = list(n).map(::string)

        fun numbers(n: JsonItem): List<Double> = list(n).map(::number)

        /** Values of which any may be missing: only `VizRead` may say so. */
        fun values(n: JsonItem): List<Double?> = list(n).map { if (salvaged && it.value == JsonValue.Null) null else number(it) }

        fun <E : Enum<E>> variant(n: JsonItem, all: List<E>, wire: (E) -> String): E {
            val s = (n.value as? JsonValue.Str)?.value ?: throw typeError(n, "string or map")
            return all.firstOrNull { wire(it) == s }
                ?: throw fail("unknown variant `$s`, expected ${expectedList(all.map(wire))}", n.end)
        }

        fun tone(f: Fields): VizTone? = optional(f, "tone") { variant(it, VizTone.entries, VizTone::wire) }

        fun mark(n: JsonItem, what: String, key: String): VizMark {
            val f = fields(n, "struct $what", listOf("label", key, "tone"))
            return VizMark(string(required(f, "label")), number(required(f, key)), tone(f))
        }

        fun visualization(root: JsonItem): Visualization {
            val members = (root.value as? JsonValue.Obj)?.members ?: throw VizError.Json("top level must be an object")
            val kind = (members.lastOrNull { it.key == "type" }?.value as? JsonValue.Str)?.value
                ?: throw VizError.Json("missing or non-string `type`")
            if (salvaged && kind == "text") {
                val text = (members.lastOrNull { it.key == "text" }?.value as? JsonValue.Str)?.value
                if (text != null) {
                    val f = fields(root, "struct Visualization", emptyList(), deny = false)
                    // Nothing is allowed by name here, so look the two up directly.
                    val all = members.associate { it.key to JsonItem(it.value, it.end) }
                    val found = Fields(all, f.end)
                    return Visualization(string(required(found, "title")), string(required(found, "summary")), VizContent.Plain(text), root.value)
                }
            }
            val allowed = VizSchema.fields[kind] ?: throw VizError.Json("unsupported visualization type `$kind`")
            members.firstOrNull { it.key !in allowed }?.let { unknown ->
                val takes = allowed.drop(4).joinToString(", ") { "`$it`" }
                throw VizError.Json("unknown field `${unknown.key}` (a $kind takes $takes)")
            }
            val f = fields(root, "struct Visualization", allowed, deny = false)
            val v = required(f, "version")
            val written = v.value as? JsonValue.Num
            if (written == null || !written.integer) throw typeError(v, "u8")
            if (written.value < 0 || written.value > 255) throw fail("invalid value: integer `${written.text}`, expected u8", v.end)
            val title = string(required(f, "title"))
            val summary = string(required(f, "summary"))
            return Decoder(bytes, salvaged, at = root.end).content(kind, f, written.value.toInt(), title, summary, root.value)
        }

        fun content(kind: String, f: Fields, version: Int, title: String, summary: String, json: JsonValue): Visualization {
            val content: VizContent = when (kind) {
                "bar" -> VizContent.Bar(
                    list(required(f, "bars")).map { mark(it, "BarMark", "value") },
                    xLabel = optional(f, "x_label", ::string), yLabel = optional(f, "y_label", ::string),
                    unit = optional(f, "unit", ::string),
                )
                "heatmap" -> VizContent.Heatmap(
                    strings(required(f, "x_labels")), strings(required(f, "y_labels")),
                    list(required(f, "values")).map(::values), optional(f, "unit", ::string),
                )
                "treemap" -> VizContent.Treemap(
                    list(required(f, "items")).map { mark(it, "TreemapItem", "weight") }, optional(f, "unit", ::string),
                )
                "mockup" -> VizContent.Mockup(list(required(f, "nodes")).map(::mockNode))
                "line" -> {
                    val series = list(required(f, "series")).map { n ->
                        val s = fields(n, "struct LineSeries", listOf("label", "values", "tone"))
                        VizSeries(string(required(s, "label")), values(required(s, "values")), tone(s))
                    }
                    val area = f.map["area"]?.let { (it.value as? JsonValue.Bool)?.value ?: throw typeError(it, "a boolean") } ?: false
                    VizContent.Line(
                        strings(required(f, "x_labels")), series, area,
                        xLabel = optional(f, "x_label", ::string), yLabel = optional(f, "y_label", ::string),
                        unit = optional(f, "unit", ::string),
                    )
                }
                "donut" -> VizContent.Donut(
                    list(required(f, "parts")).map { mark(it, "DonutPart", "value") }, optional(f, "unit", ::string),
                )
                "stats" -> VizContent.Stats(
                    list(required(f, "tiles")).map { n ->
                        val t = fields(n, "struct StatTile", listOf("label", "value", "delta", "trend", "tone"))
                        VizTile(
                            string(required(t, "label")), string(required(t, "value")),
                            delta = optional(t, "delta", ::string), trend = optional(t, "trend", ::numbers), tone = tone(t),
                        )
                    },
                )
                "table" -> VizContent.Table(strings(required(f, "columns")), list(required(f, "rows")).map(::row))
                "timeline" -> VizContent.Timeline(
                    list(required(f, "events")).map(::event), optional(f, "ticks", ::strings), optional(f, "unit", ::string),
                )
                "flow" -> {
                    val nodes = list(required(f, "nodes")).map { n ->
                        val g = fields(n, "struct FlowNode", listOf("id", "label", "detail", "tone", "group"))
                        VizNode(
                            string(required(g, "id")), string(required(g, "label")),
                            detail = optional(g, "detail", ::string), tone = tone(g), group = optional(g, "group", ::string),
                        )
                    }
                    val edges = (f.map["edges"]?.let(::list) ?: emptyList()).map { n ->
                        val e = fields(n, "struct FlowEdge", listOf("from", "to", "label"))
                        VizEdge(string(required(e, "from")), string(required(e, "to")), optional(e, "label", ::string))
                    }
                    VizContent.Flow(nodes, edges)
                }
                else -> VizContent.Layers(
                    list(required(f, "layers")).map { n ->
                        val l = fields(n, "struct Layer", listOf("label", "detail", "items", "tone"))
                        VizLayer(
                            string(required(l, "label")), detail = optional(l, "detail", ::string),
                            items = l.map["items"]?.let(::strings) ?: emptyList(), tone = tone(l),
                        )
                    },
                )
            }
            if (version != VizSchema.VERSION) throw VizError.Version(version)
            return Visualization(title, summary, content, json)
        }

        fun cell(n: JsonItem): VizCell = when (val v = n.value) {
            is JsonValue.Num -> VizCell.Number(v.value)
            is JsonValue.Str -> VizCell.Text(v.value)
            else -> throw fail("data did not match any variant of untagged enum TableCell", n.end)
        }

        fun row(n: JsonItem): VizRow {
            try {
                if (n.value is JsonValue.Arr) return VizRow(list(n).map(::cell))
                if (n.value is JsonValue.Obj) {
                    val f = fields(n, "struct TonedRow", listOf("cells", "tone"))
                    return VizRow(list(required(f, "cells")).map(::cell), tone(f))
                }
            } catch (_: VizError) {
                // Said below, as serde says it of an untagged enum.
            }
            throw fail("data did not match any variant of untagged enum TableRow", n.end)
        }

        fun time(n: JsonItem): VizTime = when (val v = n.value) {
            is JsonValue.Num -> VizTime.Number(v.value)
            is JsonValue.Str -> VizTime.Tick(v.value)
            else -> throw fail("data did not match any variant of untagged enum TimePoint", n.end)
        }

        fun event(n: JsonItem): VizEvent {
            val f = fields(n, "struct TimelineEvent", listOf("label", "start", "end", "lane", "tone"))
            return VizEvent(
                string(required(f, "label")), time(required(f, "start")),
                end = optional(f, "end", ::time), lane = optional(f, "lane", ::string), tone = tone(f),
            )
        }

        fun mockNode(n: JsonItem): MockNode {
            val f = fields(n, "struct MockNode", listOf("kind", "text", "value", "tone", "device", "children"))
            return MockNode(
                kind = variant(required(f, "kind"), MockKind.entries, MockKind::wire),
                text = optional(f, "text", ::string),
                value = optional(f, "value", ::string),
                tone = tone(f),
                device = optional(f, "device") { variant(it, MockDevice.entries, MockDevice::wire) },
                children = (f.map["children"]?.let(::list) ?: emptyList()).map(::mockNode),
            )
        }
    }

    // Validation

    private fun invalid(message: String) = VizError.Invalid(message)

    private fun validate(viz: Visualization) {
        text("title", viz.title, required = true)
        text("summary", viz.summary, required = true)
        when (val c = viz.content) {
            is VizContent.Bar -> {
                dataset("bar", c.bars.size)
                optionalText("x_label", c.xLabel)
                optionalText("y_label", c.yLabel)
                shortOptional("unit", c.unit)
                c.bars.forEachIndexed { i, bar ->
                    text("bars[$i].label", bar.label, required = false)
                    number("bars[$i].value", bar.value)
                }
            }
            is VizContent.Heatmap -> {
                val xs = c.xLabels
                val ys = c.yLabels
                shortOptional("unit", c.unit)
                if (xs.isEmpty() || ys.isEmpty()) throw invalid("heatmap axes must be nonempty")
                if (xs.size > VizSchema.MAX_HEAT_COLUMNS || xs.size.toLong() * ys.size > VizSchema.MAX_HEAT_CELLS) {
                    throw invalid("heatmap has more than ${VizSchema.MAX_HEAT_CELLS} cells or ${VizSchema.MAX_HEAT_COLUMNS} columns")
                }
                if (c.values.size != ys.size || c.values.any { it.size != xs.size }) {
                    throw invalid("heatmap values must have one row per y label and one value per x label")
                }
                for ((axis, labels) in listOf("x_labels" to xs, "y_labels" to ys)) {
                    labels.forEachIndexed { i, l -> text("$axis[$i]", l, required = false) }
                }
                c.values.forEachIndexed { r, row -> row.forEachIndexed { k, v -> point("values[$r][$k]", v) } }
            }
            is VizContent.Treemap -> {
                dataset("treemap", c.items.size)
                shortOptional("unit", c.unit)
                c.items.forEachIndexed { i, item ->
                    text("items[$i].label", item.label, required = false)
                    number("items[$i].weight", item.value)
                    if (item.value <= 0) throw invalid("items[$i].weight must be positive")
                }
            }
            is VizContent.Mockup -> {
                if (c.nodes.isEmpty()) throw invalid("mockup nodes must be nonempty")
                val count = intArrayOf(0)
                c.nodes.forEachIndexed { i, node -> validateNode(node, 1, false, count, "nodes[$i]") }
            }
            is VizContent.Line -> {
                if (c.xLabels.size < 2) throw invalid("line needs at least two x labels")
                if (c.xLabels.size > VizSchema.MAX_LINE_POINTS) throw invalid("line has more than ${VizSchema.MAX_LINE_POINTS} points")
                labels("x_labels", c.xLabels, brief = false)
                optionalText("x_label", c.xLabel)
                optionalText("y_label", c.yLabel)
                shortOptional("unit", c.unit)
                if (c.series.isEmpty() || c.series.size > VizSchema.MAX_SERIES) throw invalid("line needs 1 to ${VizSchema.MAX_SERIES} series")
                c.series.forEachIndexed { i, s ->
                    text("series[$i].label", s.label, required = false)
                    if (s.values.size != c.xLabels.size) throw invalid("series[$i] must have one value per x label")
                    s.values.forEachIndexed { p, v -> point("series[$i].values[$p]", v) }
                }
            }
            is VizContent.Donut -> {
                if (c.parts.isEmpty() || c.parts.size > VizSchema.MAX_PARTS) throw invalid("donut needs 1 to ${VizSchema.MAX_PARTS} parts")
                shortOptional("unit", c.unit)
                c.parts.forEachIndexed { i, p ->
                    text("parts[$i].label", p.label, required = false)
                    number("parts[$i].value", p.value)
                    if (p.value < 0) throw invalid("parts[$i].value must not be negative")
                }
                if (c.parts.all { it.value == 0.0 }) throw invalid("donut needs a part above 0")
            }
            is VizContent.Stats -> {
                if (c.tiles.isEmpty() || c.tiles.size > VizSchema.MAX_TILES) throw invalid("stats needs 1 to ${VizSchema.MAX_TILES} tiles")
                c.tiles.forEachIndexed { i, t ->
                    text("tiles[$i].label", t.label, required = false)
                    short("tiles[$i].value", t.value)
                    shortOptional("tiles[$i].delta", t.delta)
                    t.trend?.let { trend ->
                        if (trend.size < 2 || trend.size > VizSchema.MAX_TREND) {
                            throw invalid("tiles[$i].trend needs 2 to ${VizSchema.MAX_TREND} values")
                        }
                        trend.forEachIndexed { p, v -> number("tiles[$i].trend[$p]", v) }
                    }
                }
            }
            is VizContent.Table -> {
                if (c.columns.isEmpty() || c.columns.size > VizSchema.MAX_COLUMNS) throw invalid("table needs 1 to ${VizSchema.MAX_COLUMNS} columns")
                labels("columns", c.columns, brief = false)
                if (c.rows.isEmpty() || c.rows.size > VizSchema.MAX_ROWS) throw invalid("table needs 1 to ${VizSchema.MAX_ROWS} rows")
                if (c.rows.size * c.columns.size > VizSchema.MAX_TABLE_CELLS) throw invalid("table has more than ${VizSchema.MAX_TABLE_CELLS} cells")
                c.rows.forEachIndexed { i, row ->
                    if (row.cells.size != c.columns.size) throw invalid("rows[$i] must have one cell per column")
                    row.cells.forEachIndexed { k, cell ->
                        when (cell) {
                            is VizCell.Number -> number("rows[$i][$k]", cell.value)
                            is VizCell.Text -> text("rows[$i][$k]", cell.value, required = false)
                        }
                    }
                }
            }
            is VizContent.Timeline -> {
                val events = c.events
                if (events.isEmpty() || events.size > VizSchema.MAX_EVENTS) throw invalid("timeline needs 1 to ${VizSchema.MAX_EVENTS} events")
                shortOptional("unit", c.unit)
                c.ticks?.let { ticks ->
                    if (ticks.isEmpty() || ticks.size > VizSchema.MAX_TICKS) throw invalid("timeline ticks need 1 to ${VizSchema.MAX_TICKS} labels")
                    labels("ticks", ticks, brief = true)
                    val seen = HashSet<String>()
                    ticks.forEachIndexed { i, t -> if (!seen.add(t)) throw invalid("ticks[$i] repeats `$t`") }
                }
                val lanes = LinkedHashSet<String>()
                events.forEachIndexed { i, e ->
                    text("events[$i].label", e.label, required = false)
                    e.lane?.let {
                        short("events[$i].lane", it)
                        lanes.add(it)
                    }
                    val start = timePoint("events[$i].start", e.start, c.ticks)
                    e.end?.let {
                        if (timePoint("events[$i].end", it, c.ticks) < start) throw invalid("events[$i] ends before it starts")
                    }
                }
                if (lanes.size > VizSchema.MAX_LANES) throw invalid("timeline has more than ${VizSchema.MAX_LANES} lanes")
            }
            is VizContent.Flow -> {
                val nodes = c.nodes
                val edges = c.edges
                if (nodes.isEmpty() || nodes.size > VizSchema.MAX_FLOW_NODES) throw invalid("flow needs 1 to ${VizSchema.MAX_FLOW_NODES} nodes")
                if (edges.size > VizSchema.MAX_FLOW_EDGES) throw invalid("flow has more than ${VizSchema.MAX_FLOW_EDGES} edges")
                val ids = HashSet<String>()
                nodes.forEachIndexed { i, n ->
                    val path = "nodes[$i]"
                    identifier("$path.id", n.id)
                    if (!ids.add(n.id)) throw invalid("$path.id `${n.id}` is not unique")
                    text("$path.label", n.label, required = false)
                    optionalText("$path.detail", n.detail)
                    shortOptional("$path.group", n.group)
                }
                val pairs = HashSet<Pair<String, String>>()
                edges.forEachIndexed { i, e ->
                    for ((end, id) in listOf("from" to e.from, "to" to e.to)) {
                        if (id !in ids) throw invalid("edges[$i].$end names no node `$id`")
                    }
                    if (e.from == e.to) throw invalid("edges[$i] connects `${e.from}` to itself")
                    if (!pairs.add(e.from to e.to)) throw invalid("edges[$i] repeats `${e.from}` -> `${e.to}`")
                    shortOptional("edges[$i].label", e.label)
                }
            }
            is VizContent.Layers -> {
                if (c.layers.isEmpty() || c.layers.size > VizSchema.MAX_LAYERS) throw invalid("layers needs 1 to ${VizSchema.MAX_LAYERS} layers")
                c.layers.forEachIndexed { i, l ->
                    text("layers[$i].label", l.label, required = false)
                    optionalText("layers[$i].detail", l.detail)
                    if (l.items.size > VizSchema.MAX_LAYER_ITEMS) throw invalid("layers[$i] has more than ${VizSchema.MAX_LAYER_ITEMS} items")
                    labels("layers[$i].items", l.items, brief = true)
                }
            }
            is VizContent.Plain -> throw invalid("text isn't a type")
        }
    }

    private fun validateNode(node: MockNode, depth: Int, inFrame: Boolean, count: IntArray, path: String) {
        if (depth > VizSchema.MAX_MOCK_DEPTH) throw invalid("$path exceeds maximum mockup depth ${VizSchema.MAX_MOCK_DEPTH}")
        count[0]++
        if (count[0] > VizSchema.MAX_MARKS) throw invalid("mockup has more than ${VizSchema.MAX_MARKS} nodes")
        node.text?.let { text("$path.text", it, required = false) }
        optionalText("$path.value", node.value)
        if (!node.kind.isContainer && node.children.isNotEmpty()) throw invalid("$path leaf node cannot have children")
        if ((node.device != null) != (node.kind == MockKind.Frame)) {
            throw invalid("$path `device` belongs on a frame, and every frame needs one")
        }
        fun noValue(what: String) {
            if (node.value != null) throw invalid("$path $what cannot have a value")
        }
        fun needs(v: String?, field: String) {
            if (v == null) throw invalid("$field is required")
        }
        when (node.kind) {
            MockKind.Row, MockKind.Column -> if (node.text != null || node.value != null) throw invalid("$path row/column cannot have text or value")
            MockKind.Card, MockKind.List, MockKind.Nav -> noValue("container")
            MockKind.Frame -> {
                noValue("frame")
                if (inFrame) throw invalid("$path frames cannot nest")
            }
            MockKind.Tabs -> {
                if (node.text != null) throw invalid("$path tabs take their labels from text children")
                if (node.children.isEmpty() || node.children.size > VizSchema.MAX_TABS) {
                    throw invalid("$path tabs need 1 to ${VizSchema.MAX_TABS} text children")
                }
                if (node.children.any { it.kind != MockKind.Text }) throw invalid("$path tabs children must be text nodes")
                val active = node.value
                if (active != null && node.children.none { it.text == active }) throw invalid("$path.value must name one of its tabs")
            }
            MockKind.Text, MockKind.Button, MockKind.Badge, MockKind.Input -> needs(node.text, "$path.text")
            MockKind.Metric -> {
                needs(node.text, "$path.text")
                needs(node.value, "$path.value")
            }
            MockKind.Toggle -> {
                needs(node.text, "$path.text")
                val v = node.value
                if (v != null && v != "on" && v != "off") throw invalid("$path.value must be `on` or `off`")
            }
            MockKind.Progress -> if (node.value?.let(VizSchema::progressFraction) == null) {
                throw invalid("$path.value must be a percentage from 0 to 100")
            }
            MockKind.Avatar -> {
                needs(node.text, "$path.text")
                noValue("avatar")
            }
            MockKind.Image -> {
                val v = node.value
                if (v != null && v !in VizSchema.imageShapes) {
                    throw invalid("$path.value must be one of ${VizSchema.imageShapes.joinToString(", ")}")
                }
            }
            MockKind.Divider -> if (node.text != null || node.value != null) throw invalid("$path divider cannot have text or value")
        }
        node.children.forEachIndexed { i, child ->
            validateNode(child, depth + 1, inFrame || node.kind == MockKind.Frame, count, "$path.children[$i]")
        }
    }

    private fun dataset(name: String, count: Int) {
        if (count == 0) throw invalid("$name dataset must be nonempty")
        if (count > VizSchema.MAX_MARKS) throw invalid("$name dataset has $count marks; maximum is ${VizSchema.MAX_MARKS}")
    }

    private fun scalars(s: String): Int = s.codePointCount(0, s.length)

    private fun text(field: String, value: String, required: Boolean) {
        val length = scalars(value)
        if (required && value.isBlank()) throw invalid("$field must be nonempty")
        if (length > VizSchema.MAX_TEXT) throw invalid("$field is $length characters; maximum is ${VizSchema.MAX_TEXT}")
        if (value.any { it.isISOControl() }) throw invalid("$field contains a control character")
    }

    private fun optionalText(field: String, value: String?) {
        if (value != null) text(field, value, required = true)
    }

    private fun short(field: String, value: String) {
        text(field, value, required = true)
        val length = scalars(value)
        if (length > VizSchema.MAX_SHORT) throw invalid("$field is $length characters; maximum is ${VizSchema.MAX_SHORT}")
    }

    private fun shortOptional(field: String, value: String?) {
        if (value != null) short(field, value)
    }

    private fun labels(field: String, values: List<String>, brief: Boolean) {
        values.forEachIndexed { i, v ->
            text("$field[$i]", v, required = false)
            if (brief && scalars(v) > VizSchema.MAX_SHORT) throw invalid("$field[$i] is over ${VizSchema.MAX_SHORT} characters")
        }
    }

    private fun identifier(field: String, value: String) {
        short(field, value)
        if (!value.all { it in 'a'..'z' || it in 'A'..'Z' || it in '0'..'9' || it == '-' || it == '_' }) {
            throw invalid("$field may use only letters, digits, `-` and `_`")
        }
    }

    private fun timePoint(field: String, point: VizTime, ticks: List<String>?): Double = when (point) {
        is VizTime.Number -> {
            if (ticks != null) throw invalid("$field must name a tick when `ticks` is set")
            number(field, point.value)
            point.value
        }
        is VizTime.Tick -> {
            if (ticks == null) throw invalid("$field is a string, so the timeline needs `ticks`")
            val i = ticks.indexOf(point.value)
            if (i < 0) throw invalid("$field `${point.value}` is not one of the ticks")
            i.toDouble()
        }
    }

    private fun number(field: String, value: Double) {
        if (!value.isFinite() || kotlin.math.abs(value) > VizSchema.MAX_ABS) {
            throw invalid("$field must be finite and between -${VizSchema.MAX_ABS} and ${VizSchema.MAX_ABS}")
        }
    }

    private fun point(field: String, value: Double?) {
        if (value == null) throw invalid("$field has no value")
        number(field, value)
    }

    // A block still being written

    /**
     * What can be read from a block still arriving: its type and title once each is written in
     * full, and the visualization as far as it's written in whole marks (the text cut back to the
     * last complete element of an open array and closed, when that validates). [complete]: the
     * top-level object has closed, so only the fence is missing.
     */
    data class Partial(val kind: String? = null, val title: String? = null, val drawable: Visualization? = null, val complete: Boolean = false)

    private class Open(
        val array: Boolean,
        /** Just past its last complete member (just past the bracket while it has none). */
        var good: Int,
    ) {
        /** An object is past a key's `:` and so reading a value. */
        var value = false
    }

    /**
     * `trek_core::visualization::parse_partial`: one linear scan, then a few bounded parses. Marks
     * still being written are left out rather than guessed at, so `12` never shows on its way to `128`.
     */
    fun partial(payload: String): Partial {
        val bytes = payload.toByteArray(Charsets.UTF_8)
        var kind: String? = null
        var title: String? = null
        val stack = mutableListOf<Open>()
        var inString = false
        var escaped = false
        var stringStart = 0
        var key: Pair<Int, Int>? = null
        var end: Int? = null
        fun text(from: Int, to: Int) = String(bytes, from, to - from, Charsets.UTF_8)
        var i = 0
        scan@ while (i < bytes.size) {
            val c = (bytes[i].toInt() and 0xFF).toChar()
            if (inString) {
                if (escaped) {
                    escaped = false
                } else if (c == '\\') {
                    escaped = true
                } else if (c == '"') {
                    inString = false
                    if (stack.isEmpty()) break@scan
                    val top = stack.last()
                    val isValue = top.array || top.value
                    if (isValue) top.good = i + 1
                    if (stack.size == 1) {
                        val k = key
                        if (!isValue) {
                            key = stringStart to i + 1
                        } else if (k != null) {
                            key = null
                            val value = { runCatching { JsonReader.parse(text(stringStart, i + 1)) }.getOrNull() as? JsonValue.Str }
                            when (text(k.first, k.second)) {
                                "\"type\"" -> kind = value()?.value
                                "\"title\"" -> title = value()?.value
                            }
                        }
                    }
                }
                i++
                continue
            }
            when {
                c == '"' && stack.isNotEmpty() -> {
                    inString = true
                    stringStart = i
                }
                c == '{' || c == '[' -> {
                    if (stack.size == 1) key = null
                    stack.add(Open(array = c == '[', good = i + 1))
                }
                c == '}' || c == ']' -> {
                    if (stack.isEmpty()) break@scan
                    stack.removeAt(stack.lastIndex)
                    if (stack.isEmpty()) {
                        end = i + 1
                        break@scan
                    }
                    stack.last().good = i + 1
                }
                c == ':' -> stack.lastOrNull()?.value = true
                c == ',' -> {
                    stack.lastOrNull()?.let {
                        it.good = i
                        it.value = false
                    }
                    if (stack.size == 1) key = null
                }
                else -> if (stack.isEmpty() && c != ' ' && c != '\n' && c != '\r' && c != '\t' && c != '\u000C') break@scan
            }
            i++
        }
        if (bytes.size > VizSchema.MAX_PAYLOAD_BYTES) return Partial(kind, title)
        val closed = end
        if (closed != null) return Partial(kind, title, runCatching { parse(text(0, closed)) }.getOrNull(), complete = true)
        // Where to cut: each open array, innermost first, then the top-level object itself.
        val cuts = stack.indices.reversed().filter { it == 0 || stack[it].array }.take(4)
        for (k in cuts) {
            val s = StringBuilder(text(0, stack[k].good))
            for (open in stack.subList(0, k + 1).asReversed()) s.append(if (open.array) ']' else '}')
            val viz = runCatching { parse(s.toString()) }.getOrNull()
            if (viz != null) return Partial(kind, title, viz)
        }
        return Partial(kind, title)
    }
}
