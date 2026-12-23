package dev.trek.mobile.math

import kotlin.math.abs
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** The desktop's layout cases (crates/trek-math/src/layout.rs), measured by the font tables alone. */
class MathLayoutTest {
    private fun set(tex: String, display: Boolean) = MathLayout.typeset(MathParse.parse(tex), display) { _, _ -> null }

    private fun MathBox.glyphs() = items.filterIsInstance<MathItem.Glyph>()

    private fun MathBox.has(text: String) = glyphs().any { it.text == text }

    private fun width(face: MathFace, c: Int) = MathLayout.metrics(face, c)!!.w

    @Test
    fun everySymbolInTheTableHasMetrics() {
        // What the table names, the fonts can draw (a few KaTeX builds from pieces).
        val missing = MathParse.symbols.filterValues { s ->
            val face = if (s.italic) MathFace.MathItalic else s.face
            MathLayout.metrics(face, s.ch) == null && MathLayout.metrics(MathFace.Main, s.ch) == null
        }.keys
        assertTrue("$missing", missing.size < 40)
        assertTrue(MathParse.symbols.size > 700)
    }

    @Test
    fun aFractionStacksAroundTheAxis() {
        val b = set("\\frac{a}{b}", true)
        val rule = b.items.filterIsInstance<MathItem.Rule>().first()
        assertTrue("the bar sits on the axis: $rule", abs(rule.y + rule.h / 2 - 0.25) < 1e-4)
        assertTrue("${b.h} ${b.d}", b.h > 0.9 && b.d > 0.6)
        assertTrue(b.glyphs().any { it.text == "a" && it.y > 0.5 })
        assertTrue(b.glyphs().any { it.text == "b" && it.y < -0.5 })
        // Inline, it's smaller and tighter.
        val inline = set("\\frac{a}{b}", false)
        assertTrue(inline.h < b.h && inline.d < b.d)
        assertTrue(inline.glyphs().any { abs(it.size - 0.7) < 1e-6 })
    }

    @Test
    fun scriptsAreSmallerAndOffset() {
        val two = set("x^2", false).glyphs().first { it.text == "2" }
        assertTrue("$two", two.y > 0.3 && abs(two.size - 0.7) < 1e-6 && two.x > 0.5)
        assertTrue(set("e^{x^{2}}", false).glyphs().any { it.text == "2" && abs(it.size - 0.5) < 1e-6 })
        assertTrue(set("x_i", false).glyphs().any { it.text == "i" && it.y < 0 })
    }

    @Test
    fun relationsAndBinariesGetTheirSpace() {
        val tight = set("ab", false).w
        val rel = set("a=b", false).w
        assertTrue("$rel $tight", abs(rel - tight - width(MathFace.Main, '='.code) - 2 * 5.0 / 18) < 1e-4)
        // A leading minus is a sign, not an operator.
        val neg = set("-a", false).w
        val a = set("a", false).w
        assertTrue(abs(neg - width(MathFace.Main, 0x2212) - a) < 1e-4)
    }

    @Test
    fun displayOperatorsAreLargeWithLimits() {
        val d = set("\\sum_{i=1}^n i", true)
        val t = set("\\sum_{i=1}^n i", false)
        assertTrue(d.h > t.h && d.d > t.d)
        assertTrue(d.glyphs().any { it.face == MathFace.Size2 })
        assertTrue(t.glyphs().any { it.face == MathFace.Size1 })
    }

    @Test
    fun delimitersGrowWithTheirContent() {
        val small = set("\\left( x \\right)", true)
        val big = set("\\left( \\frac{a}{b} \\right)", true)
        val tall = set("\\left( \\begin{matrix} a \\\\ b \\\\ c \\\\ d \\\\ e \\end{matrix} \\right)", true)
        assertTrue(small.h < big.h && big.h < tall.h)
        assertTrue("built from pieces", tall.glyphs().any { it.text == "\u239B" && it.face == MathFace.Size4 })
    }

    @Test
    fun rootsBoxesAndRows() {
        val r = set("\\sqrt{x}", false)
        assertTrue(r.has("\u221A"))
        val nth = set("\\sqrt[3]{x}", false)
        assertTrue(nth.w >= r.w && nth.has("3"))
        assertTrue(set("\\boxed{0.0162}", true).items.any { it is MathItem.Frame })
        val rows = set("a = b \\\\ c = d", true)
        assertTrue(rows.h + rows.d > 2)
    }

    @Test
    fun inlineBoxesCanSitOnABaseline() {
        // The text view takes an inline formula only with its baseline inside it.
        val all = listOf(
            "\\vec{v}", "\\hat\\theta", "\\bar{x}", "x", "-", "=", "\\cdot", ".", "\\overrightarrow{AB}", "\\not=", "\\cancel{x}",
        )
        for (tex in all) {
            val b = set(tex, false)
            assertTrue("$tex: ${b.h} ${b.d}", b.h > 0 && b.d >= 0)
        }
    }

    @Test
    fun unknownCommandsShowTheirNames() {
        assertTrue(set("\\frobnicate{x}", false).has("\\frobnicate"))
    }

    @Test
    fun fuzzLayoutIsFinite() {
        val pieces = listOf(
            "\\frac", "\\sqrt", "[", "]", "{", "}", "^", "_", "&", "\\\\", "\\left(", "\\right)", "\\middle|", "\\begin{bmatrix}",
            "\\end{bmatrix}", "\\begin{cases}", "\\end{cases}", "\\begin{aligned}", "\\end{aligned}", "x", "1", " ", "\\alpha",
            "\\text{a b}", "\\boxed", "\\hat", "\\widehat", "\\overbrace", "\\underbrace", "\\over", "\\displaystyle", "\\not",
            "\\limits", "'", "\\hline", "\\Big(", "\\zzz", "é", "\\sum", "\\int", "\\lim", "\\xrightarrow", "\\cancel", "\\overset",
            "\\binom", "\\tag{1}", "\\kern-3mu", "\\hspace{2em}", "\\vec", "\\overline",
        )
        val random = java.util.Random(0x5eadbeefcafef00dL)
        repeat(3000) {
            val s = buildString { repeat(random.nextInt(24)) { append(pieces[random.nextInt(pieces.size)]) } }
            for (display in listOf(false, true)) {
                val b = set(s, display)
                assertTrue("$s: ${b.w} ${b.h} ${b.d}", b.w.isFinite() && b.h.isFinite() && b.d.isFinite() && b.w >= 0 && b.h + b.d >= 0)
            }
        }
    }

    @Test
    fun nestedRadicalsStaySmall() {
        // The parser stops nesting without braces at a fixed depth; layout is not quadratic.
        val start = System.nanoTime()
        val b = set("\\sqrt".repeat(4000) + "x", true)
        assertTrue(System.nanoTime() - start < 3_000_000_000L)
        assertTrue("${b.items.size}", b.items.size < 20_000)
    }

    @Test
    fun aFormulaWithAnUnknownCommandIsNotTypeset() {
        assertEquals(null, MathRender.typeset("\\frobnicate{x}", false, 20f) { _, _ -> null })
        assertEquals(null, MathRender.typeset("", false, 20f) { _, _ -> null })
        val drawn = MathRender.typeset("x^2", true, 20f) { _, _ -> null }!!
        assertTrue(drawn.width > 0 && drawn.height > drawn.baseline && drawn.baseline > 0)
    }
}
