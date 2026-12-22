package dev.trek.mobile.math

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** The desktop's parser cases (crates/trek-math/src/parse.rs). */
class MathParseTest {
    private fun parse(tex: String) = MathParse.parse(tex)

    private fun ch(c: Int) = String(Character.toChars(c))

    private fun syms(nodes: List<MathNode>): String = nodes.joinToString("") {
        when (it) {
            is MathNode.Sym -> ch(it.ch)
            is MathNode.Text -> it.text
            is MathNode.Unknown -> it.name
            is MathNode.Group -> "{${syms(it.body)}}"
            else -> "·"
        }
    }

    @Test
    fun parsesTheBayesAnswer() {
        val nodes = parse(" P(\\theta=1\\mid T=+) =\\frac{0.99(0.001)}{0.99(0.001)+0.06(0.999)} \\approx \\boxed{0.0162482}. ")
        assertTrue(nodes.any { it is MathNode.Frac })
        assertTrue(nodes.any { it is MathNode.Boxed })
        assertTrue(nodes.any { it is MathNode.Sym && it.ch == 0x3B8 && it.face == MathFace.MathItalic })
        assertTrue(nodes.any { it is MathNode.Sym && it.ch == 0x2223 && it.cls == MathClass.Rel })
        assertTrue(nodes.any { it is MathNode.Sym && it.ch == 0x2248 && it.cls == MathClass.Rel })
        assertTrue(nodes.none { it is MathNode.Unknown })
        assertTrue(!MathParse.hasUnknown(nodes))
    }

    @Test
    fun scriptsAttachAndNest() {
        val nodes = parse("x_{i}^{2^{n}} + y'")
        val first = nodes[0] as MathNode.Scripts
        assertEquals("i", syms(first.sub!!))
        assertTrue(first.sup!![0] is MathNode.Scripts)
        assertEquals("\u2032", syms((nodes.last() as MathNode.Scripts).sup!!))
        // Scripts on nothing still show.
        assertTrue(parse("^2")[0] is MathNode.Scripts)
    }

    @Test
    fun fontsAndText() {
        val bb = (parse("\\mathbb{R}")[0] as MathNode.Group).body[0] as MathNode.Sym
        assertTrue(bb.ch == 'R'.code && bb.face == MathFace.Ams)
        val bf = (parse("\\mathbf{v}")[0] as MathNode.Group).body[0] as MathNode.Sym
        assertEquals(MathFace.MainBold, bf.face)
        assertEquals("{if }x", syms(parse("\\text{if } x")))
        assertEquals("{costs \$5 and {x}}", syms(parse("\\text{costs \\\$5 and \$x\$}")))
        assertTrue(parse("\\operatorname{argmax}_x")[0] is MathNode.Scripts)
        val lim = parse("\\lim_{n\\to\\infty}")[0] as MathNode.Scripts
        assertTrue((lim.base as MathNode.Op).limits)
    }

    @Test
    fun environments() {
        val a = (parse("\\begin{pmatrix} a & b \\\\ c & d \\end{pmatrix}")[0] as MathNode.Array).array
        assertEquals(2, a.rows.size)
        assertEquals(2, a.rows[0].size)
        assertEquals('('.code to ')'.code, a.left to a.right)
        val c = (parse("f(x)=\\begin{cases} 1 & x>0 \\\\ 0 & \\text{otherwise} \\end{cases}")[5] as MathNode.Array).array
        assertEquals(MathArray.Kind.Cases(display = false), c.kind)
        val arr = (parse("\\begin{array}{c|c} 1 & 2 \\\\ \\hline 3 & 4 \\end{array}")[0] as MathNode.Array).array
        assertEquals(listOf(1), arr.colRules)
        assertEquals(listOf(1), arr.rowRules)
        val al = (parse("\\begin{aligned} a &= b \\\\ &= c \\\\ \\end{aligned}")[0] as MathNode.Array).array
        assertEquals(2, al.rows.size)
    }

    @Test
    fun leftRightAndMiddle() {
        val l = parse("\\left( \\frac{a}{b} \\middle| c \\right]")[0] as MathNode.LeftRight
        assertEquals(listOf('('.code, '|'.code, ']'.code), l.delims)
        assertEquals(2, l.parts.size)
        // An unclosed `\left` closes at the end.
        val open = parse("\\left\\{ x")[0] as MathNode.LeftRight
        assertEquals(listOf('{'.code, MathParse.NO_DELIM), open.delims)
    }

    @Test
    fun unknownCommandsKeepTheirNamesAndArguments() {
        val nodes = parse("\\foo{x} + \\bar y")
        assertEquals("\\foo{x}", syms(nodes.take(2)))
        assertTrue(MathParse.hasUnknown(nodes))
        assertEquals('%'.code, (parse("\\%")[0] as MathNode.Sym).ch)
        assertEquals('%'.code, (parse("50%")[2] as MathNode.Sym).ch)
    }

    @Test
    fun brokenTexNeverThrowsOrLosesText() {
        val broken = listOf(
            "\\frac{a}", "\\frac", "x^", "_", "{{{", "}}}", "\\left(", "\\right)", "\\begin{matrix} a &", "\\end{matrix}",
            "\\sqrt[", "\\sqrt[3", "\\text{abc", "\$", "\\\\", "\\", "\\begin{array}{", "a''''^2_3_4", "\\not", "\\hspace{",
            "\\kern", "\\genfrac{}{}{}{}",
        )
        for (s in broken) parse(s)
        parse("{".repeat(500) + "x" + "}".repeat(500))
        assertEquals("a}b", syms(parse("a}b")))
    }

    @Test
    fun multiByteWhitespaceIsJustSpace() {
        for (ws in listOf("\u00A0", "\u0085", "\u2003", "\u202F", "\u3000")) {
            assertEquals(ws.codePointAt(0).toString(16), syms(parse("a b")), syms(parse("a${ws}b")))
            parse("x$ws=${ws}1$ws")
            parse("\\frac$ws{a}$ws{b}")
            parse("\\alpha$ws\\beta")
        }
    }

    @Test
    fun deepTextBracesDoNotOverflowTheStack() {
        parse("\\text{" + "{".repeat(100_000) + "x")
        parse("\\text{" + "{".repeat(100_000) + "x" + "}".repeat(100_000))
    }

    @Test
    fun fuzzNeverThrows() {
        val pieces = listOf(
            "\\frac", "\\sqrt", "[", "]", "{", "}", "^", "_", "&", "\\\\", "\\left", "\\right", "\\middle", "(", ")", "|",
            "\\begin{pmatrix}", "\\end{pmatrix}", "\\begin{cases}", "\\end{cases}", "\\begin{array}{c|l}", "\\end{array}",
            "x", "1", " ", "\\alpha", "\\text{", "\$", "\\boxed", "\\hat", "\\overbrace", "\\over", "\\displaystyle", "\\not",
            "\\limits", "'", "\\hline", "\\big", "\\unknowncmd", "é", "日", "\\operatorname*", "\\xrightarrow[", "\\mathbb",
            "\\binom", "\\tag", "\\kern", "%", "~", "\\,", "\u00A0", "\u202F", "\u3000", "\u2003", "\u0085",
        )
        val random = java.util.Random(0x1e3779b97f4a7c15L)
        repeat(6000) {
            val s = buildString { repeat(random.nextInt(30)) { append(pieces[random.nextInt(pieces.size)]) } }
            parse(s)
        }
    }

    @Test
    fun argumentLessCommandChainsDoNotOverflowASmallStack() {
        for (cmd in listOf("\\hat", "\\frac", "\\sqrt", "\\overline", "\\boxed")) {
            var failed: Throwable? = null
            val thread = Thread(null, { parse(cmd.repeat(2000) + "x") }, "small", 256 * 1024)
            thread.setUncaughtExceptionHandler { _, e -> failed = e }
            thread.start()
            thread.join()
            assertEquals(cmd, null, failed)
        }
    }

    @Test
    fun aLineBreakInAFormulaIsASpace() {
        // `\` then a line break is TeX's control space `\ `, not a command Trek doesn't know.
        for ((tex, same) in listOf(
            "a \\\nb" to "a \\ b",
            "\\text{a\\\nb}" to "\\text{a\\ b}",
            "a \\\r\nb" to "a \\ b",
            "\\text{a\\\r\nb}" to "\\text{a\\ b}",
            "\\text{a\nb}" to "\\text{a b}",
            "\\text{a\r\nb}" to "\\text{a b}",
        )) {
            val nodes = parse(tex)
            assertTrue("$tex is shown as its source", !MathParse.hasUnknown(nodes))
            assertEquals(tex, parse(same), nodes)
        }
        assertTrue(parse("a \\\nb").any { it is MathNode.Space })
        assertEquals("{a b}", syms(parse("\\text{a\\\nb}")))
        assertEquals("{a b}", syms(parse("\\text{a\\\r\nb}")))
    }
}
