package dev.trek.mobile.math

import dev.trek.mobile.math.MathDetect.Part
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The desktop's cases (crates/trek-math/src/detect.rs), and the iPhone's for display maths. */
class MathDetectTest {
    /** The formulas in [s], as written. */
    private fun found(s: String): List<String> {
        val b = s.encodeToByteArray()
        return MathDetect.regions(b).map { it.source(b) }
    }

    private fun regions(s: String) = MathDetect.regions(s)

    private fun tex(s: String): List<String> {
        val b = s.encodeToByteArray()
        return MathDetect.regions(b).map { it.tex(b) }
    }

    private fun noneIn(vararg texts: String) {
        for (s in texts) assertEquals(s, emptyList<String>(), found(s))
    }

    @Test
    fun findsTheFourDelimiters() {
        assertEquals(listOf("\$e^{i\\pi}+1=0\$"), found("Euler: \$e^{i\\pi}+1=0\$."))
        assertEquals(listOf("\\(a^2+b^2=c^2\\)"), found("so \\(a^2+b^2=c^2\\) holds"))
        assertEquals(listOf("\$\$\n\\int_0^1 x\\,dx\n\$\$"), found("\$\$\n\\int_0^1 x\\,dx\n\$\$"))
        assertEquals(
            listOf("\\[ P(\\theta=1\\mid T=+) \\approx \\boxed{0.0162}. \\]"),
            found("rule, \\[ P(\\theta=1\\mid T=+) \\approx \\boxed{0.0162}. \\]"),
        )
        val r = regions("x \\[a\\] y \$b\$")[0]
        assertTrue(r.delim.display && r.closed)
        assertTrue(!regions("x \$b\$")[0].delim.display)
    }

    @Test
    fun displayMathsSpansLinesButNotParagraphs() {
        assertEquals(listOf("\\[\na = b \\\\\nc = d\n\\]"), found("\\[\na = b \\\\\nc = d\n\\]"))
        noneIn("\\[\na = b\n\nc = d\n\\]", "\$\$\na\n\nb\n\$\$ c\n\nmore")
    }

    @Test
    fun moneyIsNotMaths() {
        noneIn(
            "It costs \$5 and \$10.",
            "between \$1,000 and \$2,000",
            "\$5-\$10 range",
            "Pay \$5, then \$6 more",
            "I have \$3",
            "\$ 5 and 6 \$",
            "US\$5 vs US\$6",
            // An escaped dollar is a dollar.
            "\\\$5 and \\\$10 and \\\$x\\\$",
        )
        assertEquals(listOf("\$x\$"), found("\\\$5 but \$x\$"))
    }

    @Test
    fun shellIsNotMaths() {
        noneIn(
            "echo \$HOME and \$PATH",
            "export PATH=\$HOME/bin:\$PATH",
            "run \$(pwd) and \$(date)",
            "use \${HOME} or \${PATH}",
            "cost: \$FOO, \$BAR",
        )
        // But `$n$th` is maths.
        assertEquals(listOf("\$n\$"), found("the \$n\$th term"))
    }

    @Test
    fun codeIsNeverMaths() {
        noneIn(
            "use `\$x\$` and `\\(y\\)`",
            "``a \$x\$ ` b``",
            "```sh\necho \$A \$B\$\n\\[x\\]\n```",
            "~~~\n\$x\$\n~~~",
            "- item\n  ```\n  \$x\$\n  ```",
            // An unclosed fence runs to the end.
            "```\n\$x\$",
        )
        // Maths after the code still counts; an unmatched backtick is just a backtick.
        assertEquals(listOf("\$b\$"), found("`\$a\$` then \$b\$"))
        assertEquals(listOf("\$b\$"), found("```\n\$a\$\n```\n\$b\$"))
        assertEquals(listOf("\$c\$"), found("a ` b \$c\$"))
    }

    @Test
    fun escapedBackslashesAreNotDelimiters() {
        // `\\[` is an escaped backslash, then a bracket.
        noneIn("a \\\\[b\\\\] c", "\\\\(x\\\\)")
    }

    @Test
    fun unclosedMathsAtTheEndIsStillBeingWritten() {
        val open = listOf("By Bayes, \\[ P(\\theta" to 10, "\$\$\n\\frac{a}" to 0, "so \\(x^" to 3, "a\n\n\$\$" to 3)
        for ((s, start) in open) {
            val r = regions(s)
            assertEquals(s, 1, r.size)
            assertTrue("$s: $r", !r[0].closed && r[0].start == start && r[0].end == s.encodeToByteArray().size)
        }
        // Single dollars never are; neither is an opener a paragraph break left behind.
        assertTrue(regions("costs \$5").isEmpty())
        assertTrue(regions("\\[ a\n\nmore text").isEmpty())
        assertTrue(regions("\$\$ a\n\nmore").isEmpty())
        // Once it closes, it's whole.
        assertTrue(regions("\\[ P(\\theta) \\]")[0].closed)
    }

    @Test
    fun neighbouringFormulasAreEachFound() {
        val s = "- Inline: \\(e^{i\\pi} + 1 = 0\\), \$\\sqrt{2} \\approx 1.4142\$, \$x_{n+1} = x_n - \\frac{f(x_n)}{f'(x_n)}\$, " +
            "and \$\\hat\\theta\$, \$\\bar{x}\$, \$\\vec{v}\$, \$\\alpha \\le \\beta \\ne \\gamma\$."
        assertEquals(
            listOf(
                "\\(e^{i\\pi} + 1 = 0\\)",
                "\$\\sqrt{2} \\approx 1.4142\$",
                "\$x_{n+1} = x_n - \\frac{f(x_n)}{f'(x_n)}\$",
                "\$\\hat\\theta\$",
                "\$\\bar{x}\$",
                "\$\\vec{v}\$",
                "\$\\alpha \\le \\beta \\ne \\gamma\$",
            ),
            found(s),
        )
    }

    @Test
    fun inlineMathsStopsAtANewListItem() {
        noneIn("- a \$x\n- b y\$")
        assertEquals(listOf("\$a +\nb\$"), found("\$a +\nb\$"))
    }

    @Test
    fun texIsBetweenTheDelimiters() {
        assertEquals(listOf(" x^2 ", "y", "z", "w"), tex("a \\[ x^2 \\] b \$y\$ c \\(z\\) \$\$w\$\$"))
        assertEquals("\na \\\\\nb\n", tex("> \\[\n> a \\\\\n> b\n> \\]")[0])
        assertEquals(" a + b", tex("x \\[ a + b")[0])
    }

    @Test
    fun wholeAcceptsOneFormulaOnly() {
        assertNotNull(MathDetect.whole("\$x\$"))
        assertEquals(MathDetect.Delim.Bracket, MathDetect.whole("\\[ a \\]")?.delim)
        assertEquals(false, MathDetect.whole("\\[ a + ")?.closed)
        assertNull(MathDetect.whole("\$x\$ and \$y\$"))
        assertNull(MathDetect.whole("\$5 and \$"))
    }

    @Test
    fun formulasOverSeveralLinesAreJoined() {
        assertEquals("Then:\n\n\$\$x = 1\$\$\n\nSo.", MathDetect.joinLines("Then:\n\n\$\$\nx = 1\n\$\$\n\nSo."))
        assertEquals("\\[a b\\]", MathDetect.joinLines("\\[\r\n a\r\n b\r\n\\]"))
        assertEquals("no maths\nhere", MathDetect.joinLines("no maths\nhere"))
    }

    @Test
    fun aBackslashAtALinesEndStaysOneSpaceWhenJoined() {
        // `\` then a line break is TeX's `\ `: joined, the backslash stays and one space follows.
        for ((text, joined) in listOf(
            "\$\$\na \\\nb\n\$\$" to "\$\$a \\ b\$\$",
            "\$\$\n\\text{a\\\nb}\n\$\$" to "\$\$\\text{a\\ b}\$\$",
            "\$\$\r\na \\\r\nb\r\n\$\$" to "\$\$a \\ b\$\$",
            "\$\$\r\n\\text{a\\\r\nb}\r\n\$\$" to "\$\$\\text{a\\ b}\$\$",
        )) {
            assertEquals(text, joined, MathDetect.joinLines(text))
            val tex = joined.removePrefix("\$\$").removeSuffix("\$\$")
            assertTrue("$tex is shown as its source", !MathParse.hasUnknown(MathParse.parse(tex)))
        }
    }

    @Test
    fun displayMathsInAParagraphStandsOnItsOwn() {
        assertEquals(
            listOf(Part.Words("We get"), Part.Formula("a+b", "\$\$a+b\$\$"), Part.Words("here.")),
            MathDetect.splitDisplay("We get \$\$a+b\$\$ here."),
        )
        assertEquals(listOf(Part.Formula("x = 1", "\$\$x = 1\$\$")), MathDetect.splitDisplay("\$\$x = 1\$\$"))
        assertNull(MathDetect.splitDisplay("inline \$x\$ only"))
        assertNull(MathDetect.splitDisplay("still \$\$ open"))
    }

    @Test
    fun neverThrowsOnOddText() {
        val pieces = listOf(
            "\$", "\$\$", "\\", "(", ")", "[", "]", "\\(", "\\[", "\\)", "\\]", "`", "```", "\n",
            "\n\n", " ", "x", "é", "日本", "5", "> ", "- ", "{", "}", "~~~", "\\\$", "\r\n",
        )
        val random = java.util.Random(0x2545f4914f6cdd1dL)
        repeat(4000) {
            val s = buildString { repeat(random.nextInt(24)) { append(pieces[random.nextInt(pieces.size)]) } }
            val b = s.encodeToByteArray()
            for (r in MathDetect.regions(b)) {
                assertTrue(s, r.end <= b.size && r.start in 0..r.end)
                r.tex(b)
            }
            MathDetect.joinLines(s)
            MathDetect.splitDisplay(s)
        }
    }

    @Test
    fun unterminatedDisplayOpenersAreNotRescanned() {
        val text = "\\[ ".repeat(60_000) + "\n\nafter \\[ b \\] done"
        val start = System.nanoTime()
        val got = found(text)
        assertTrue("took ${(System.nanoTime() - start) / 1_000_000} ms", System.nanoTime() - start < 3_000_000_000L)
        assertEquals(listOf("\\[ b \\]"), got)
        // An opener whose body is empty doesn't stop a later one in the same paragraph.
        assertEquals(listOf("\\[ x \\]"), found("\\[\\] \\[ x \\]"))
    }
}
