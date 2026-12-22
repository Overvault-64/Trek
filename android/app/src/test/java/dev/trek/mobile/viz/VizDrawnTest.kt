package dev.trek.mobile.viz

import dev.trek.mobile.demo.VIZ_GALLERY
import dev.trek.mobile.ui.MarkdownParser
import dev.trek.mobile.ui.MdBlock
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Where a block ends in an answer, and what the charts draw with besides their marks. */
class VizDrawnTest {
    private val json = """{"version":1,"title":"t","type":"bar","bars":[{"label":"a","value":1}]}"""

    @Test
    fun aFenceInsideTheBlockTakesNothingWithIt() {
        val blocks = MarkdownParser.blocks("Before.\n\n```trek-viz\n```json\n$json\n```\n```\n\nAfter **it**.")
        assertEquals(3, blocks.size)
        val code = blocks[1] as MdBlock.Code
        assertEquals("trek-viz", code.lang)
        assertTrue(code.closed)
        assertEquals("a", (VizRead.read(code.text).viz.content as VizContent.Bar).bars.single().label)
        assertEquals(MdBlock.Paragraph("After **it**."), blocks[2])
    }

    @Test
    fun aFenceStillOpenIsNotClosed() {
        val code = MarkdownParser.blocks("```trek-viz\n{\"version\":1").single() as MdBlock.Code
        assertEquals(false, code.closed)
        // A line with words after its backticks doesn't close a block.
        val rust = MarkdownParser.blocks("````md\n```rust\nfn x() {}\n```\n````").single() as MdBlock.Code
        assertEquals("```rust\nfn x() {}\n```", rust.text)
    }

    @Test
    fun tildesFenceABlockToo() {
        val code = MarkdownParser.blocks("~~~trek-viz\n$json\n~~~").single() as MdBlock.Code
        assertEquals("trek-viz", code.lang)
        assertTrue(code.closed)
        assertEquals(json, code.text)
        // Backticks with more after them on the line are code in a line, not a fence.
        assertTrue(MarkdownParser.blocks("```ls``` lists them").single() is MdBlock.Paragraph)
    }

    @Test
    fun numbersReadAsTheComputerWritesThem() {
        assertEquals("1,284", VizFormat.number(1284.0))
        assertEquals("12.8K", VizFormat.number(12_840.0))
        assertEquals("3M", VizFormat.number(3_000_000.0))
        assertEquals("1.5B", VizFormat.number(1.5e9))
        assertEquals("0.12", VizFormat.number(0.125))
        assertEquals("0.0042", VizFormat.number(0.0042))
        assertEquals("5e-7", VizFormat.number(5e-7))
        assertEquals("-2.5", VizFormat.number(-2.5))
        assertEquals("1,284,000", VizFormat.exact(1_284_000.0))
        assertEquals("0.02", VizFormat.exact(0.02))
        assertEquals("1,234.5678", VizFormat.exact(1234.5678))
        assertEquals("0.5", VizFormat.tick(0.5, 0.5))
        assertEquals("-$40", VizFormat.withUnit("-40", "$"))
        assertEquals("25.4%", VizFormat.share(25.4, 100.0))
    }

    @Test
    fun axesRoundOutToNiceSteps() {
        assertEquals(VizScale(0.0, 150.0, 50.0), VizScale.nice(0.0, 142.0, 3))
        assertEquals(VizScale(0.0, 1.0, 0.5), VizScale.nice(0.0, 0.0, 2))
        assertEquals(listOf(-5.0, 0.0, 5.0, 10.0), VizScale.nice(-4.0, 9.0, 2).ticks)
        // A number too small to have a power of ten still gets an axis of real numbers.
        val tiny = VizScale.nice(0.0, 1e-323, 3)
        assertTrue((tiny.ticks + tiny.frac(1e-323)).all { it.isFinite() })
    }

    @Test
    fun treemapTilesFillTheirBoundsByWeight() {
        val tiles = VizLayout.squarify(listOf(6.0, 3.0, 1.0, 0.0), 100f, 50f)
        assertEquals(5000f, tiles.sumOf { (it.width * it.height).toDouble() }.toFloat(), 1f)
        assertEquals(3000f, tiles[0].width * tiles[0].height, 1f)
        assertEquals(0f, tiles[3].width, 0f)
        assertTrue(tiles.all { it.x + it.width <= 100.01f && it.y + it.height <= 50.01f })
    }

    @Test
    fun flowsRankByTheLongestPathAndSendCyclesBack() {
        val flow = VizLayout.flow(4, listOf(0 to 1, 1 to 2, 0 to 2, 2 to 0, 2 to 3), listOf(null, null, null, null))
        assertEquals(listOf(0, 1, 2, 3), flow.rank.toList())
        assertEquals(listOf(false, false, false, true, false), flow.back.toList())
        assertEquals(1, flow.routes[2].size)
    }

    @Test
    fun spansShareARowOnlyWhenTheyDontOverlap() {
        assertEquals(listOf(0, 1, 0), VizLayout.pack(listOf(0.0 to 2.0, 1.0 to 3.0, 2.0 to 4.0), 0.0).toList())
    }

    @Test
    fun everyKindOfTheDemoReadsWholeAndHasItsTable() {
        for (answer in VIZ_GALLERY) {
            val kind = answer.substringAfter("\"type\":\"").substringBefore('"')
            val code = MarkdownParser.blocks(answer).filterIsInstance<MdBlock.Code>().single()
            val drawn = VizRead.read(code.text)
            assertEquals(kind, drawn.viz.kind)
            assertEquals(kind, emptyList<String>(), drawn.notes)
            assertTrue(drawn.viz.accessibleDescription.startsWith("Visualization: "))
            if (kind != "mockup") assertNotNull(VizDataTable.of(drawn.viz))
        }
        val bar = VizRead.read("""{"version":1,"title":"a|b","type":"bar","bars":[{"label":"x, y","value":2}]}""")
        val table = VizDataTable.of(bar.viz)!!
        assertEquals("| Label | Value |\n| --- | ---: |\n| x, y | 2 |\n", table.markdown)
        assertEquals("Label,Value\n\"x, y\",2\n", table.csv)
    }
}
