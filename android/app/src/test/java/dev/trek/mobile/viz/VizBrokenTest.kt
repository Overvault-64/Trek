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
}
