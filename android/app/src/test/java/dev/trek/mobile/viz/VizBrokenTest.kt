package dev.trek.mobile.viz

import com.dokar.quickjs.QuickJs
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min

/**
 * A finished `trek-viz` block always draws: the cases every reader shares
 * (crates/trek-core/fixtures/viz-broken.json), every slip that can be made in a good block
 * (script/site/test/viz-slips.mjs, the browser's own list), and blocks made to hurt. The iPhone's
 * VizBrokenTests.
 */
class VizBrokenTest {
    private class Case(
        val name: String,
        val block: String,
        val viz: Visualization,
        val notes: List<String>,
        val whole: Map<String, String>,
    )

    /** The repository's root: tests run in the module's folder. */
    private val root = generateSequence(File("").absoluteFile) { it.parentFile }.first { File(it, "crates/trek-core").isDirectory }

    private fun cases(): List<Case> {
        val all = JsonReader.parse(File(root, "crates/trek-core/fixtures/viz-broken.json").readText()) as JsonValue.Arr
        return all.items.map { entry ->
            val members = (entry.value as JsonValue.Obj).members
            fun value(key: String) = members.firstOrNull { it.key == key }?.value
            fun text(v: JsonValue?) = (v as? JsonValue.Str)?.value ?: ""
            fun list(v: JsonValue?) = (v as? JsonValue.Arr)?.items?.map { it.value } ?: emptyList()
            Case(
                name = text(value("name")),
                block = text(value("block")),
                viz = VizParse.salvaged(value("viz")!!),
                notes = list(value("notes")).map(::text),
                whole = list(value("whole")).associate { text(list(it)[0]) to text(list(it)[1]) },
            )
        }
    }

    @Test
    fun brokenBlocksDrawTheSameAsOnTheMacAndInTheBrowser() {
        val cases = cases()
        assertTrue(cases.size > 80)
        for (c in cases) {
            val drawn = VizRead.read(c.block)
            assertEquals(c.name, c.viz.content, drawn.viz.content)
            assertEquals(c.name, c.viz.title, drawn.viz.title)
            assertEquals(c.name, c.viz.summary, drawn.viz.summary)
            assertEquals(c.name, c.notes, drawn.notes)
            assertEquals(c.name, c.whole, drawn.whole)
            assertEquals(c.name, c.viz.content, VizRead.read(c.block + "\n").viz.content)
        }
    }

    /** Characters outside the basic plane come back through the engine as they went in. */
    @Test
    fun emojiAndOtherScriptsSurviveTheForgivingReader() {
        // A trailing comma: only the forgiving reader takes it.
        val drawn = VizRead.read("""{"version":1,"title":"🚀 Zürich 東京","summary":"S","type":"bar","bars":[{"label":"👨‍👩‍👧 é","value":1}],}""")
        assertEquals("🚀 Zürich 東京", drawn.viz.title)
        assertEquals("👨‍👩‍👧 é", (drawn.viz.content as VizContent.Bar).bars.single().label)
        val words = VizRead.questionWords("""{"question":"Why 🚀?","options":["Lift","Drag"],"answer":"Lift"}""")
        assertTrue(words, "Why 🚀?" in words && "Drag" in words)
    }

    private fun eachSlip(body: (String) -> Unit) = runBlocking {
        val module = File(root, "script/site/test/viz-slips.mjs").readText()
        val js = QuickJs.create(Dispatchers.Unconfined)
        try {
            js.evaluate<Any?>(
                "globalThis.structuredClone = (v) => JSON.parse(JSON.stringify(v));\n" +
                    ("\n" + module).replace("\nexport ", "\n") +
                    "\nfunction* every() { for (const [kind, body] of Object.entries(GOOD)) yield* slips(common(kind, body)); }" +
                    "\nglobalThis.all = every();\nnull",
            )
            while (true) {
                // A batch at a time, each block as a JSON string on its own line.
                val batch = js.evaluate<String>(
                    "(() => { const out = []; for (let i = 0; i < 500; i++) { const n = all.next(); if (n.done) break; " +
                        "out.push(n.value); } return JSON.stringify(out); })()",
                )
                val blocks = (JsonReader.parse(batch) as JsonValue.Arr).items
                if (blocks.isEmpty()) break
                for (b in blocks) body((b.value as JsonValue.Str).value)
            }
        } finally {
            js.close()
        }
    }

    @Test
    fun everySlipInAGoodBlockStillDraws() {
        var count = 0
        var listed = 0
        eachSlip { block ->
            count++
            val drawn = VizRead.read(block)
            val content = drawn.viz.content
            if (content is VizContent.Plain) {
                listed++
                if (content.text.isEmpty()) assertTrue(block, drawn.notes.isNotEmpty())
            }
        }
        assertTrue("$count slips", count > 40_000)
        // The engine read them: had it failed, every refused block would be shown as its text.
        assertTrue("$listed of $count shown as text", listed < count / 4)
    }

    @Test
    fun anAxisHasWholeStepsWhateverTheNumbers() {
        for (values in sizes.filter { v -> v.all { abs(it) <= 1e15 } }) {
            for (target in listOf(1, 3, 4, 6)) {
                val scale = VizScale.nice(values.min(), values.max(), target)
                assertTrue("$values: $scale", scale.step > 0 && scale.hi > scale.lo)
                assertTrue("$values: ${scale.ticks}", scale.ticks.size in 2..12 && scale.ticks.all { it.isFinite() })
                assertTrue("$values: ${values.map(scale::frac)}", values.all { scale.frac(it) in -1e-9..1 + 1e-9 })
            }
        }
        // Small ones still stand apart.
        val small = VizScale.nice(0.0, 2e-200, 3)
        assertTrue("$small", small.frac(2e-200) > 0.6 && abs(small.frac(1e-200) * 2 - small.frac(2e-200)) < 1e-9)
    }

    @Test
    fun numbersOfEverySizeAreRead() {
        for ((name, block) in sized()) {
            val viz = VizRead.read(block).viz
            val table = VizDataTable.of(viz)?.markdown ?: ""
            assertTrue("$name: $table", "NaN" !in table && "Infinity" !in table)
            val content = viz.content
            if (content is VizContent.Treemap) {
                val tiles = VizLayout.squarify(content.items.map { it.value }, 343f, 230f)
                val numbers = tiles.flatMap { listOf(it.x, it.y, it.width, it.height) }
                assertTrue("$name: $tiles", numbers.all { it.isFinite() && it >= 0 })
                assertEquals(name, 343f * 230f, tiles.sumOf { (it.width * it.height).toDouble() }.toFloat(), 2f)
            }
        }
        // Each type drew as itself for some of the sizes, not only as its text.
        val drawn = sized().map { (_, block) -> VizRead.read(block).viz.content }.filter { it !is VizContent.Plain }.map { it.kind }.toSet()
        assertEquals(setOf("bar", "line", "donut", "treemap", "heatmap", "stats", "timeline"), drawn)
    }

    @Test
    fun blocksMadeToHurtAreReadSoonToo() {
        val deep = "[".repeat(100_000)
        val wide = "[" + "{\"label\":\"a\",\"value\":1},".repeat(40_000) + "]"
        val hostile = listOf(
            "deep lists" to deep,
            "deep objects" to "{\"a\":".repeat(60_000),
            "a deep title" to "{\"title\":$deep",
            "very many bars" to "{\"type\":\"bar\",\"bars\":$wide}",
            "one long string" to "{\"title\":\"" + "x".repeat(2_000_000) + "\"}",
            "quotes" to "\"".repeat(200_000),
            "backslashes" to "{\"title\":\"" + "\\".repeat(200_000),
            "braces and fences" to "```json\n{".repeat(30_000),
            "every key twice" to "{" + "type:'bar',".repeat(30_000),
            "nothing" to "",
            "null bytes" to "\u0000".repeat(5000),
        )
        // The engine's start is not the block's.
        VizRead.read("{")
        for ((name, block) in hostile) {
            val start = System.nanoTime()
            val drawn = VizRead.read(block)
            val millis = (System.nanoTime() - start) / 1_000_000
            println("viz hostile: $name ${millis}ms")
            assertTrue("$name took ${millis}ms", millis < 3_000)
            assertNotEquals(name, "", drawn.viz.content.typeName)
        }
        // And the engine still reads after all of them.
        assertNull(VizRead.read("""{"version":1,"title":"T","summary":"S","type":"bar","bars":[{"label":"a","value":1}],}""").viz.content as? VizContent.Plain)
    }

    companion object {
        /** Values down to the smallest there is, alone and beside large ones: the iPhone's list. */
        val sizes: List<List<Double>> = listOf(
            listOf(1e-300, 2e-300), listOf(5e-324), listOf(1e-323, 2e-323), listOf(0.0, 0.0), listOf(1e-300, 1e15),
            listOf(1e300, 1e-300), listOf(-5e-324, -2e-323), listOf(-1e-300, 1e-300), listOf(-2e-323, 1e-323),
            listOf(-1e15, -1e-300), listOf(100.0, 100.00000000000003),
        )

        /** A block of each type that draws numbers, for each of [sizes]: its name and its text. */
        fun sized(): List<Pair<String, String>> = sizes.flatMap { values ->
            val list = values.joinToString(",", "[", "]")
            fun named(key: String) = values.withIndex().joinToString(",", "[", "]") { (i, v) -> """{"label":"p$i","$key":$v}""" }
            val names = values.indices.joinToString(",", "[", "]") { "\"x$it\"" }
            val events = values.joinToString(",", "[", "]") { """{"label":"e","start":${min(it, 0.0)},"end":${max(it, 0.0)}}""" }
            val bodies = sortedMapOf(
                "bar" to "\"bars\":${named("value")}",
                "line" to "\"x_labels\":$names,\"series\":[{\"label\":\"s\",\"values\":$list}]",
                "donut" to "\"parts\":${named("value")}",
                "treemap" to "\"items\":${named("weight")}",
                "heatmap" to "\"x_labels\":$names,\"y_labels\":[\"y\"],\"values\":[$list]",
                "stats" to "\"tiles\":[{\"label\":\"t\",\"value\":\"1\",\"trend\":$list}]",
                "timeline" to "\"events\":$events",
            )
            bodies.map { (type, body) -> "$type of $values" to """{"version":1,"title":"T","summary":"S","type":"$type",$body}""" }
        }
    }
}
