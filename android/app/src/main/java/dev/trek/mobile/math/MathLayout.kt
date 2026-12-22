package dev.trek.mobile.math

import kotlin.math.ceil
import kotlin.math.max
import kotlin.math.min

/** What a box draws. */
sealed interface MathItem {
    fun shifted(dx: Double, dy: Double): MathItem

    /** Text on a baseline at (x, y), [size] ems tall. */
    data class Glyph(val x: Double, val y: Double, val text: String, val face: MathFace, val size: Double) : MathItem {
        override fun shifted(dx: Double, dy: Double) = copy(x = x + dx, y = y + dy)
    }

    /** A filled rectangle; [y] its bottom. */
    data class Rule(val x: Double, val y: Double, val w: Double, val h: Double) : MathItem {
        override fun shifted(dx: Double, dy: Double) = copy(x = x + dx, y = y + dy)
    }

    /** A rectangle's outline, [t] thick; [y] its bottom. */
    data class Frame(val x: Double, val y: Double, val w: Double, val h: Double, val t: Double) : MathItem {
        override fun shifted(dx: Double, dy: Double) = copy(x = x + dx, y = y + dy)
    }

    /**
     * A stroke corner to corner, [t] thick: bottom-left to top-right ([forward]) or top-left to
     * bottom-right; [y] the rectangle's bottom.
     */
    data class Strike(val x: Double, val y: Double, val w: Double, val h: Double, val t: Double, val forward: Boolean) : MathItem {
        override fun shifted(dx: Double, dy: Double) = copy(x = x + dx, y = y + dy)
    }
}

/** A box: its width, height above the baseline and depth below, and what's drawn in it. */
class MathBox(
    var w: Double = 0.0,
    var h: Double = 0.0,
    var d: Double = 0.0,
    val items: MutableList<MathItem> = mutableListOf(),
    /** The italic correction of a lone glyph, which a subscript tucks under. */
    var italic: Double = 0.0,
    /** A lone glyph's skew, which centres an accent over its slant. */
    var skew: Double = 0.0,
    /** A single character: scripts sit at fixed heights rather than from its edges. */
    var charBox: Boolean = false,
) {
    /** Place [other] with its origin at (x, y) in this box, without changing this box's size. */
    fun put(other: MathBox, x: Double, y: Double) {
        for (item in other.items) items.add(item.shifted(x, y))
    }

    fun append(other: MathBox) {
        val x = w
        h = max(h, other.h)
        d = max(d, other.d)
        w += other.w
        put(other, x, 0.0)
    }

    /** This box raised by [dy]. */
    fun shifted(dy: Double): MathBox =
        MathBox(w, h + dy, d - dy, items.mapTo(mutableListOf()) { it.shifted(0.0, dy) }, italic, skew, charBox)

    companion object {
        fun kern(w: Double) = MathBox(w = w)
    }
}

/**
 * Typesetting: the parsed formula as boxes (glyphs, rules and drawn shapes placed in ems around a
 * baseline) following TeX's rules as KaTeX implements them, with the KaTeX fonts' metrics: Trek on
 * iPhone's layout (MathLayout.swift, itself the desktop's math/layout.rs). Coordinates: x to the
 * right, y up from the baseline; one em is the formula's font size.
 */
object MathLayout {
    /**
     * Typeset [nodes]: display maths, or inline (text style). [measure] gives the width in ems of
     * text the font tables can't (`\text{…}` runs, characters outside the KaTeX fonts).
     */
    fun typeset(nodes: List<MathNode>, display: Boolean, measure: (String, MathFace) -> Double?): MathBox {
        val env = Env(if (display) MathStyle.Display else MathStyle.Text, false)
        val t = Typesetter(measure)
        val tags = nodes.filterIsInstance<MathNode.Tag>()
        val body = nodes.filter { it !is MathNode.Tag }
        // `\\` and `&` outside an environment: rows, aligned at the `&`s when there are any.
        val b = if (body.any { it == MathNode.Newline || it == MathNode.Tab }) {
            val aligned = body.contains(MathNode.Tab)
            val array = MathParse.rowsOf(
                body,
                if (aligned) MathArray.Kind.Aligned else MathArray.Kind.Gathered,
                if (aligned) emptyList() else listOf(MathArray.Align.Center),
                MathParse.NO_DELIM to MathParse.NO_DELIM,
            )
            t.array(array, env)
        } else {
            t.list(body, env)
        }
        for (tag in tags) {
            b.append(MathBox.kern(2.0))
            val wrapped = listOf(MathNode.Sym('('.code, MathFace.Main, MathClass.Open)) + tag.body +
                MathNode.Sym(')'.code, MathFace.Main, MathClass.Close)
            b.append(t.list(wrapped, env.with(MathStyle.Text)))
        }
        return sanitize(b)
    }

    /** Depth, height, italic correction, skew and width of a glyph. */
    class Metrics(val d: Double, val h: Double, val italic: Double, val skew: Double, val w: Double)

    /** The metrics of [ch] in [face], when the face has it. */
    fun metrics(face: MathFace, ch: Int): Metrics? = tables[face.ordinal][ch]

    private val tables: List<Map<Int, Metrics>> by lazy {
        fun read(text: String): Map<Int, Metrics> {
            val out = HashMap<Int, Metrics>()
            for (line in text.split('\n')) {
                val v = line.split(' ')
                if (v.size != 6) continue
                val cp = v[0].toIntOrNull() ?: continue
                fun n(i: Int) = v[i].toDoubleOrNull() ?: 0.0
                out[cp] = Metrics(n(1), n(2), n(3), n(4), n(5))
            }
            return out
        }
        val t = MathTables
        // In MathFace's order.
        listOf(
            t.MAIN_REGULAR, t.MAIN_BOLD, t.MAIN_ITALIC, t.MAIN_BOLD_ITALIC, t.MATH_ITALIC, t.MATH_BOLD_ITALIC, t.AMS_REGULAR,
            t.CALIGRAPHIC_REGULAR, t.FRAKTUR_REGULAR, t.SCRIPT_REGULAR, t.SANS_SERIF_REGULAR, t.TYPEWRITER_REGULAR,
            t.SIZE1_REGULAR, t.SIZE2_REGULAR, t.SIZE3_REGULAR, t.SIZE4_REGULAR,
        ).map(::read)
    }

    /** Whatever went wrong upstream, a box the renderer can trust: finite and not negative. */
    private fun sanitize(b: MathBox): MathBox {
        fun ok(v: Double) = if (v.isFinite()) v else 0.0
        b.w = max(ok(b.w), 0.0)
        b.h = ok(b.h)
        b.d = ok(b.d)
        if (b.h + b.d < 0) b.d = -b.h
        fun finite(vararg v: Double) = v.all { it.isFinite() }
        b.items.removeAll { item ->
            when (item) {
                is MathItem.Glyph -> !(finite(item.x, item.y, item.size) && item.size > 0)
                is MathItem.Rule -> !finite(item.x, item.y, item.w, item.h) || item.w < 0 || item.h < 0
                is MathItem.Frame -> !finite(item.x, item.y, item.w, item.h) || item.w < 0 || item.h < 0
                is MathItem.Strike -> !finite(item.x, item.y, item.w, item.h) || item.w < 0 || item.h < 0
            }
        }
        return b
    }
}

/** TeX's font dimensions, for text, script and scriptscript sizes (KaTeX's `sigmasAndXis`). */
private object Sigma {
    val xHeight = doubleArrayOf(0.431, 0.431, 0.431)
    val num1 = doubleArrayOf(0.677, 0.732, 0.925)
    val num2 = doubleArrayOf(0.394, 0.384, 0.387)
    val num3 = doubleArrayOf(0.444, 0.471, 0.504)
    val denom1 = doubleArrayOf(0.686, 0.752, 1.025)
    val denom2 = doubleArrayOf(0.345, 0.344, 0.532)
    val sup1 = doubleArrayOf(0.413, 0.503, 0.504)
    val sup2 = doubleArrayOf(0.363, 0.431, 0.404)
    val sup3 = doubleArrayOf(0.289, 0.286, 0.294)
    val sub1 = doubleArrayOf(0.150, 0.143, 0.200)
    val sub2 = doubleArrayOf(0.247, 0.286, 0.400)
    val supDrop = doubleArrayOf(0.386, 0.353, 0.494)
    val subDrop = doubleArrayOf(0.050, 0.071, 0.100)
    val delim1 = doubleArrayOf(2.390, 1.700, 1.980)
    val delim2 = doubleArrayOf(1.010, 1.157, 1.420)
    val axis = doubleArrayOf(0.25, 0.25, 0.25)
    val rule = doubleArrayOf(0.04, 0.049, 0.049)
    val bigOp1 = doubleArrayOf(0.111, 0.111, 0.111)
    val bigOp2 = doubleArrayOf(0.166, 0.166, 0.166)
    val bigOp3 = doubleArrayOf(0.2, 0.2, 0.2)
    val bigOp4 = doubleArrayOf(0.6, 0.611, 0.611)
    val bigOp5 = doubleArrayOf(0.1, 0.143, 0.143)
}

/** The style a box is set in. */
private class Env(val style: MathStyle, val cramped: Boolean) {
    val size: Double
        get() = when (style) {
            MathStyle.Display, MathStyle.Text -> 1.0
            MathStyle.Script -> 0.7
            MathStyle.ScriptScript -> 0.5
        }

    /** A font dimension at this style, in ems of the formula. */
    fun get(table: DoubleArray): Double {
        val i = when (style) {
            MathStyle.Display, MathStyle.Text -> 0
            MathStyle.Script -> 1
            MathStyle.ScriptScript -> 2
        }
        return table[i] * size
    }

    fun with(style: MathStyle) = Env(style, cramped)
    fun cramp() = Env(style, true)
    fun sup() = with(if (style == MathStyle.Display || style == MathStyle.Text) MathStyle.Script else MathStyle.ScriptScript)
    fun sub() = sup().cramp()

    fun num() = with(
        when (style) {
            MathStyle.Display -> MathStyle.Text
            MathStyle.Text -> MathStyle.Script
            else -> MathStyle.ScriptScript
        },
    )

    fun den() = num().cramp()
    val tight: Boolean get() = style == MathStyle.Script || style == MathStyle.ScriptScript
    val mu: Double get() = size / 18
}

/** The space TeX puts between atoms of classes [l] and [r], in mu. */
private fun spacing(l: MathClass, r: MathClass, tight: Boolean): Double {
    val ord = MathClass.Ord
    val op = MathClass.Op
    val bin = MathClass.Bin
    val rel = MathClass.Rel
    val open = MathClass.Open
    val close = MathClass.Close
    val punct = MathClass.Punct
    val inner = MathClass.Inner
    fun p(a: MathClass, b: MathClass) = l == a && r == b
    val mu: Double
    var always = false
    when {
        p(ord, op) || p(op, ord) || p(op, op) || p(close, op) || p(inner, op) -> {
            mu = 3.0
            always = true
        }
        p(ord, bin) || p(bin, ord) || p(bin, op) || p(bin, open) || p(bin, inner) || p(close, bin) || p(inner, bin) || p(op, bin) -> mu = 4.0
        p(ord, rel) || p(op, rel) || p(rel, ord) || p(rel, op) || p(rel, open) || p(rel, inner) || p(close, rel) || p(inner, rel) -> mu = 5.0
        p(ord, inner) || p(inner, ord) || p(inner, open) || p(inner, punct) || p(inner, inner) || p(close, inner) -> mu = 3.0
        l == punct && r != bin -> mu = 3.0
        else -> {
            mu = 0.0
            always = true
        }
    }
    return if (always || !tight) mu else 0.0
}

private val SURD_FACES = listOf(MathFace.Main, MathFace.Size1, MathFace.Size2, MathFace.Size3, MathFace.Size4)

private fun str(c: Int): String = String(Character.toChars(c))

private class Typesetter(val measure: (String, MathFace) -> Double?) {
    fun m(face: MathFace, ch: Int): MathLayout.Metrics? = MathLayout.metrics(face, ch)

    fun list(nodes: List<MathNode>, env: Env): MathBox {
        // Atoms with their classes; null is space, which doesn't change the neighbours.
        val classes = ArrayList<MathClass?>(nodes.size)
        val boxes = ArrayList<MathBox>(nodes.size)
        fun add(cls: MathClass?, box: MathBox) {
            classes.add(cls)
            boxes.add(box)
        }
        for (node in nodes) {
            when (node) {
                is MathNode.Space -> add(null, MathBox.kern(node.em * env.size))
                MathNode.Tab, MathNode.Newline -> add(null, MathBox.kern(0.5 * env.size))
                is MathNode.Styled -> add(MathClass.Ord, list(node.body, Env(node.style, env.cramped)))
                else -> atom(node, env).let { add(it.first, it.second) }
            }
        }
        // A binary operator with nothing to operate on is an ordinary symbol (TeX's rules 5, 6).
        val classed = classes.indices.filter { classes[it] != null }
        for ((k, i) in classed.withIndex()) {
            if (classes[i] != MathClass.Bin) continue
            val prev = if (k > 0) classes[classed[k - 1]] else null
            val next = if (k + 1 < classed.size) classes[classed[k + 1]] else null
            val lonely = prev == null || prev == MathClass.Bin || prev == MathClass.Op || prev == MathClass.Rel ||
                prev == MathClass.Open || prev == MathClass.Punct ||
                next == null || next == MathClass.Rel || next == MathClass.Close || next == MathClass.Punct
            if (lonely) classes[i] = MathClass.Ord
        }
        val out = MathBox()
        var prev: MathClass? = null
        for (i in boxes.indices) {
            val cls = classes[i]
            val b = boxes[i]
            if (cls != null) {
                prev?.let { out.append(MathBox.kern(spacing(it, cls, env.tight) * env.mu)) }
                prev = cls
            }
            out.append(b)
            // A lone glyph stays one, for the scripts and accents set on it.
            if (boxes.size == 1) {
                out.italic = b.italic
                out.skew = b.skew
                out.charBox = b.charBox
            }
        }
        return out
    }

    fun atom(node: MathNode, env: Env): Pair<MathClass?, MathBox> = when (node) {
        is MathNode.Sym -> node.cls to glyph(node.ch, node.face, env)
        is MathNode.Text -> MathClass.Ord to text(node.text, node.face, env)
        is MathNode.Group -> MathClass.Ord to list(node.body, env)
        is MathNode.Scripts -> scripts(node, env)
        is MathNode.Frac -> MathClass.Ord to frac(node, env)
        is MathNode.Sqrt -> MathClass.Ord to sqrt(node.index, node.body, env)
        is MathNode.Op -> MathClass.Op to op(node.glyph, node.name, env)
        is MathNode.Accent -> MathClass.Ord to accent(node.accent, node.body, env)
        is MathNode.LeftRight -> MathClass.Inner to leftRight(node.delims, node.parts, env)
        is MathNode.Big -> {
            val heights = doubleArrayOf(1.0, 1.2, 1.8, 2.4, 3.0)
            node.cls to delimiter(node.delim, heights[node.size.coerceIn(0, 4)] * env.size, env)
        }
        is MathNode.Boxed -> MathClass.Ord to boxed(node.body, env)
        is MathNode.Array -> MathClass.Ord to array(node.array, env)
        is MathNode.Phantom -> {
            val b = list(node.body, env)
            MathClass.Ord to MathBox(
                w = if (node.width) b.w else 0.0,
                h = if (node.height) b.h else 0.0,
                d = if (node.height) b.d else 0.0,
            )
        }
        is MathNode.Cancel -> MathClass.Ord to cancel(node.body, node.forward, node.back, env)
        is MathNode.Stack -> {
            val only = node.base.singleOrNull()
            val cls = if (only is MathNode.Sym && only.cls == MathClass.Rel) MathClass.Rel else MathClass.Ord
            cls to limits(list(node.base, env), 0.0, node.over, node.under, env, 0.1)
        }
        is MathNode.Arrow -> MathClass.Rel to xArrow(node.right, node.over, node.under, env)
        is MathNode.Not -> {
            val (cls, b) = atom(node.inner, env)
            (cls ?: MathClass.Rel) to not(b, env)
        }
        is MathNode.Classed -> node.cls to list(node.body, env)
        is MathNode.Tag -> MathClass.Ord to list(node.body, env)
        is MathNode.Unknown -> MathClass.Ord to text(node.name, MathFace.Main, env)
        is MathNode.Space, MathNode.Tab, MathNode.Newline, is MathNode.Styled -> MathClass.Ord to MathBox()
    }

    fun glyph(ch: Int, face: MathFace, env: Env): MathBox {
        val s = env.size
        var use = face
        val x = m(face, ch) ?: m(MathFace.Main, ch).also { use = MathFace.Main } ?: return text(str(ch), face, env)
        return MathBox(
            w = (x.w + x.italic) * s, h = x.h * s, d = x.d * s,
            items = mutableListOf(MathItem.Glyph(0.0, 0.0, str(ch), use, s)),
            italic = x.italic * s, skew = x.skew * s, charBox = true,
        )
    }

    /** A run of text in one face, set as a line. */
    fun text(text: String, face: MathFace, env: Env): MathBox {
        val s = env.size
        var h = 0.0
        var d = 0.0
        var sum = 0.0
        var i = 0
        while (i < text.length) {
            val c = text.codePointAt(i)
            i += Character.charCount(c)
            val x = m(face, c) ?: m(MathFace.Main, c)
            if (x != null) {
                h = max(h, x.h)
                d = max(d, x.d)
                sum += x.w + if (face.italic) x.italic else 0.0
            } else {
                h = max(h, 0.72)
                d = max(d, 0.2)
                // Three UTF-8 bytes or more: a full-width character.
                sum += if (c >= 0x800) 1.0 else 0.55
            }
        }
        // Spaces of any width (`\quad` gives em spaces) stand no taller than nothing.
        if (text.all { it == '\t' || Character.getType(it) == Character.SPACE_SEPARATOR.toInt() }) {
            h = 0.0
            d = 0.0
        }
        val w = measure(text, face)?.takeIf { it.isFinite() && it >= 0 } ?: sum
        return MathBox(w = w * s, h = h * s, d = d * s, items = mutableListOf(MathItem.Glyph(0.0, 0.0, text, face, s)))
    }

    fun scripts(node: MathNode.Scripts, env: Env): Pair<MathClass, MathBox> {
        val base = node.base
        val limits = node.limits
        val only = (base as? MathNode.Group)?.body?.singleOrNull()
        val (c, b) = atom(only ?: base, env)
        val cls = c ?: MathClass.Ord
        // Operators set their limits above and below in display style, or when asked.
        var opLimits = limits == true
        var isOpGlyph = false
        if (base is MathNode.Op) {
            opLimits = limits ?: (base.limits && env.style == MathStyle.Display)
            isOpGlyph = base.glyph != null
        }
        if (opLimits) {
            val slant = if (isOpGlyph) b.italic else 0.0
            val gap = if (base is MathNode.Accent) 0.1 * env.size else 0.0
            return cls to limits(b, slant, node.sup, node.sub, env, gap)
        }
        val charBox = b.charBox && !isOpGlyph
        val italic = if (charBox || isOpGlyph) b.italic else 0.0
        val supEnv = env.sup()
        val subEnv = env.sub()
        val supBox = node.sup?.let { list(it, supEnv) }
        val subBox = node.sub?.let { list(it, subEnv) }
        var supShift = if (charBox) 0.0 else b.h - supEnv.get(Sigma.supDrop)
        var subShift = if (charBox) 0.0 else b.d + subEnv.get(Sigma.subDrop)
        val minSup = if (env.style == MathStyle.Display) env.get(Sigma.sup1) else if (env.cramped) env.get(Sigma.sup3) else env.get(Sigma.sup2)
        val xh = env.get(Sigma.xHeight)
        val rule = env.get(Sigma.rule)
        if (supBox != null && subBox != null) {
            supShift = maxOf(supShift, minSup, supBox.d + 0.25 * xh)
            subShift = max(subShift, env.get(Sigma.sub2))
            val gap = (supShift - supBox.d) - (subBox.h - subShift)
            if (gap < 4 * rule) {
                subShift = 4 * rule - (supShift - supBox.d) + subBox.h
                val psi = 0.8 * xh - (supShift - supBox.d)
                if (psi > 0) {
                    supShift += psi
                    subShift -= psi
                }
            }
        } else if (subBox != null) {
            subShift = maxOf(subShift, env.get(Sigma.sub1), subBox.h - 0.8 * xh)
        } else if (supBox != null) {
            supShift = maxOf(supShift, minSup, supBox.d + 0.25 * xh)
        }
        val scriptSpace = 0.05
        val x = b.w
        val out = MathBox(w = b.w, h = b.h, d = b.d)
        out.put(b, 0.0, 0.0)
        var right = x
        if (supBox != null) {
            out.h = max(out.h, supShift + supBox.h)
            out.d = max(out.d, supBox.d - supShift)
            right = max(right, x + supBox.w)
            out.put(supBox, x, supShift)
        }
        if (subBox != null) {
            out.d = max(out.d, subShift + subBox.d)
            out.h = max(out.h, subBox.h - subShift)
            right = max(right, x - italic + subBox.w)
            out.put(subBox, x - italic, -subShift)
        }
        out.w = right + scriptSpace
        return cls to out
    }

    /** [base] with [sup] centred above it and [sub] below, as for `\sum` in display style. */
    fun limits(base: MathBox, slant: Double, sup: List<MathNode>?, sub: List<MathNode>?, env: Env, gap: Double): MathBox {
        val supBox = sup?.let { list(it, env.sup()) }
        val subBox = sub?.let { list(it, env.sub()) }
        val w = maxOf(base.w, supBox?.w ?: 0.0, subBox?.w ?: 0.0)
        val out = MathBox(w = w, h = base.h, d = base.d)
        out.put(base, (w - base.w) / 2, 0.0)
        if (supBox != null) {
            val kern = maxOf(env.get(Sigma.bigOp1), env.get(Sigma.bigOp3) - supBox.d, gap)
            val y = base.h + kern + supBox.d
            out.h = y + supBox.h + env.get(Sigma.bigOp5)
            out.put(supBox, (w - supBox.w) / 2 + slant / 2, y)
        }
        if (subBox != null) {
            val kern = maxOf(env.get(Sigma.bigOp2), env.get(Sigma.bigOp4) - subBox.h, gap)
            val y = base.d + kern + subBox.h
            out.d = y + subBox.d + env.get(Sigma.bigOp5)
            out.put(subBox, (w - subBox.w) / 2 - slant / 2, -y)
        }
        return out
    }

    fun frac(node: MathNode.Frac, outer: Env): MathBox {
        val env = node.style?.let { Env(it, outer.cramped) } ?: outer
        val rule = node.rule
        val n = list(node.num, env.num())
        val d = list(node.den, env.den())
        val ruleSpacing = env.get(Sigma.rule)
        val t = if (rule) ruleSpacing else 0.0
        val axis = env.get(Sigma.axis)
        val display = env.style == MathStyle.Display
        var numShift: Double
        val clearance: Double
        var denShift: Double
        if (display) {
            numShift = env.get(Sigma.num1)
            clearance = if (rule) 3 * t else 7 * ruleSpacing
            denShift = env.get(Sigma.denom1)
        } else {
            numShift = if (rule) env.get(Sigma.num2) else env.get(Sigma.num3)
            clearance = if (rule) t else 3 * ruleSpacing
            denShift = env.get(Sigma.denom2)
        }
        if (rule) {
            val above = (numShift - n.d) - (axis + t / 2)
            if (above < clearance) numShift += clearance - above
            val below = (axis - t / 2) - (d.h - denShift)
            if (below < clearance) denShift += clearance - below
        } else {
            val candidate = (numShift - n.d) - (d.h - denShift)
            if (candidate < clearance) {
                numShift += 0.5 * (clearance - candidate)
                denShift += 0.5 * (clearance - candidate)
            }
        }
        val width = max(n.w, d.w)
        val pad = 0.12 * env.size
        val out = MathBox(w = width + 2 * pad, h = numShift + n.h, d = denShift + d.d)
        out.put(n, pad + (width - n.w) / 2, numShift)
        out.put(d, pad + (width - d.w) / 2, -denShift)
        if (rule) out.items.add(MathItem.Rule(pad, axis - t / 2, width, t))
        val delims = node.delims
        if (delims == null || delims.size != 2) return out
        val size = if (display) env.get(Sigma.delim1) else env.get(Sigma.delim2)
        val wrapped = delimiter(delims[0], size, env)
        // The delimiters stand in for the null space on either side.
        out.w -= 2 * pad
        for (i in out.items.indices) out.items[i] = out.items[i].shifted(-pad, 0.0)
        wrapped.append(out)
        wrapped.append(delimiter(delims[1], size, env))
        return wrapped
    }

    fun sqrt(index: List<MathNode>?, body: List<MathNode>, env: Env): MathBox {
        val inner = list(body, env.cramp())
        if (inner.h <= 0) inner.h = env.get(Sigma.xHeight)
        val theta = env.get(Sigma.rule)
        val phi = if (env.style == MathStyle.Display) env.get(Sigma.xHeight) else theta
        var clearance = theta + phi / 4
        val minHeight = inner.h + inner.d + clearance + theta
        val s = env.size
        // The radical sign: the font's, at the first size tall enough, else built from its pieces
        // (a hook at the bottom, a stem as long as it must be).
        var surdFace: MathFace? = null
        var surd: MathLayout.Metrics? = null
        for (face in SURD_FACES) {
            val x = m(face, 0x221A) ?: continue
            if ((x.h + x.d) * s >= minHeight) {
                surdFace = face
                surd = x
                break
            }
        }
        val height = surd?.let { (it.h + it.d) * s } ?: minHeight
        val advance = (surd?.w ?: 1.056) * s
        val rule = 0.04 * s
        val delimDepth = height - rule
        if (delimDepth > inner.h + inner.d + clearance) clearance = (clearance + delimDepth - inner.h - inner.d) / 2
        val top = inner.h + clearance + rule
        val bottom = top - height
        val out = MathBox(w = advance + inner.w, h = top + min(theta, rule), d = max(-bottom, inner.d))
        if (surd != null) {
            out.items.add(MathItem.Glyph(0.0, top - surd.h * s, "\u221A", surdFace!!, s))
        } else {
            out.items.addAll(stacked(intArrayOf(0xE001, 0xE000, 0xE000, 0x23B7), top, bottom, env).items)
        }
        out.items.add(MathItem.Rule(advance - 0.0001, top - rule, inner.w + 0.0001, rule))
        out.put(inner, advance, 0.0)
        if (index == null) return out
        val ix = list(index, Env(MathStyle.ScriptScript, false))
        val raise = 0.6 * (out.h - out.d)
        val before = 5 * env.mu
        val back = -10 * env.mu
        val root = MathBox(w = before)
        root.h = max(root.h, raise + ix.h)
        root.d = max(root.d, ix.d - raise)
        root.put(ix, before, raise)
        root.w = max(before + ix.w + back, 0.0)
        root.append(out)
        return root
    }

    /**
     * A delimiter built from the largest font's pieces, as TeX builds tall ones: `top` and
     * `bottom` ends (and a `middle`, for braces, when it isn't the `repeat`), with the `repeat`
     * piece overlapping itself to fill between them. It spans [top] to [bottom].
     */
    fun stacked(pieces: IntArray, top: Double, bottom: Double, env: Env): MathBox {
        val (topC, repeatC, middle, bottomC) = pieces
        val s = env.size
        val face = MathFace.Size4
        fun mm(c: Int) = m(face, c) ?: MathLayout.Metrics(0.0, 0.5, 0.0, 0.0, 0.5)
        fun glyph(c: Int, y: Double) = MathItem.Glyph(0.0, y, str(c), face, s)
        val tm = mm(topC)
        val bm = mm(bottomC)
        val ends = mutableListOf<MathItem>(glyph(topC, top - tm.h * s), glyph(bottomC, bottom + bm.d * s))
        val topEnd = top - (tm.h + tm.d) * s
        val bottomStart = bottom + (bm.h + bm.d) * s
        val gaps = mutableListOf<Pair<Double, Double>>()
        if (middle != repeatC) {
            val md = mm(middle)
            val base = (top + bottom) / 2 - (md.h - md.d) / 2 * s
            ends.add(glyph(middle, base))
            gaps.add(topEnd to base + md.h * s)
            gaps.add(base - md.d * s to bottomStart)
        } else {
            gaps.add(topEnd to bottomStart)
        }
        val rm = mm(repeatC)
        val r = (rm.h + rm.d) * s
        val items = mutableListOf<MathItem>()
        for ((hi, lo) in gaps) {
            if (hi <= lo || r <= 0) continue
            // Copies that overlap a little, so no seam shows; the last one ends at `lo`.
            val n = min(max(ceil((hi - lo - r) / (r * 0.9)), 0.0).toInt().coerceAtMost(200) + 1, 200)
            val step = if (n > 1) (hi - lo - r) / (n - 1) else 0.0
            for (i in 0 until n) {
                val copyTop = if (n > 1) hi - i * step else (hi + lo + r) / 2
                items.add(glyph(repeatC, copyTop - rm.h * s))
            }
        }
        // The ends go on top of the stem.
        items.addAll(ends)
        return MathBox(w = tm.w * s, h = top, d = -bottom, items = items)
    }

    fun op(g: Int?, name: List<MathNode>, env: Env): MathBox {
        if (g == null) return list(name, env).also { it.charBox = false }
        var face = if (env.style == MathStyle.Display) MathFace.Size2 else MathFace.Size1
        if (m(face, g) == null) face = MathFace.Main
        val b = glyph(g, face, env)
        val shift = (b.h - b.d) / 2 - env.get(Sigma.axis)
        return b.shifted(-shift).also { it.charBox = false }
    }

    /** [ch] in [face] at [size] ems, as a box. */
    fun sizedGlyph(ch: Int, face: MathFace, size: Double): MathBox {
        val x = m(face, ch) ?: MathLayout.Metrics(0.0, 0.7, 0.0, 0.0, 0.5)
        return MathBox(w = x.w * size, h = x.h * size, d = x.d * size, items = mutableListOf(MathItem.Glyph(0.0, 0.0, str(ch), face, size)))
    }

    fun accent(accent: MathAccent, body: List<MathNode>, env: Env): MathBox {
        val b = list(body, env.cramp())
        val s = env.size
        val single = b.charBox
        val inkW = b.w - if (single) b.italic else 0.0
        val theta = env.get(Sigma.rule)
        val xh = env.get(Sigma.xHeight)
        val bh = b.h
        val bd = b.d
        val out = MathBox(w = b.w, h = b.h, d = b.d, italic = b.italic)
        val skew = if (single) b.skew else 0.0
        out.put(b, 0.0, 0.0)
        when (accent) {
            is MathAccent.Glyph, MathAccent.Hat, MathAccent.Tilde -> {
                // The font's accent; a wide hat or tilde from the first size wide enough.
                val mark = if (accent is MathAccent.Glyph) {
                    glyph(accent.ch, MathFace.Main, env)
                } else {
                    val c = if (accent == MathAccent.Hat) 0x2C6 else 0x2DC
                    val face = SURD_FACES.firstOrNull { f -> m(f, c)?.let { it.w * s >= inkW * 0.9 } == true } ?: MathFace.Size4
                    glyph(c, face, env)
                }
                val clearance = min(bh, xh)
                val y = bh - clearance + mark.d
                val x = (inkW - mark.w) / 2 + skew
                out.h = max(out.h, y + mark.h)
                out.put(mark, x, y)
            }
            MathAccent.Vec -> {
                // A small arrow just above the letter.
                val k = 0.62 * s
                val mark = sizedGlyph(0x2192, MathFace.Main, k)
                val y = max(bh, xh) + 0.06 * s + 0.133 * k
                val x = (inkW - mark.w) / 2 + skew
                out.h = max(out.h, y + mark.h)
                out.put(mark, x, y)
            }
            MathAccent.Overline -> {
                val y = bh + 3 * theta
                out.h = y + 2 * theta
                out.items.add(MathItem.Rule(0.0, y, inkW, theta))
            }
            MathAccent.Underline -> {
                val y = -(bd + 3 * theta) - theta
                out.d = bd + 5 * theta
                out.items.add(MathItem.Rule(0.0, y, inkW, theta))
            }
            is MathAccent.OverArrow -> {
                // The font's arrowheads with a rule between them, as long as the body.
                val k = 0.8 * s
                val base = bh + 0.08 * s + 0.133 * k
                val t = 0.04 * k
                val head = 1.0 * k
                val w = max(inkW, head)
                var from = 0.0
                var to = w
                if (accent.right) {
                    out.put(sizedGlyph(0x2192, MathFace.Main, k), w - head, base)
                    to = w - head * 0.5
                }
                if (accent.left) {
                    out.put(sizedGlyph(0x2190, MathFace.Main, k), 0.0, base)
                    from = head * 0.5
                }
                if (to > from) out.items.add(MathItem.Rule(from, base + 0.25 * k - t / 2, to - from, t))
                out.w = max(out.w, w)
                out.h = base + 0.367 * k
            }
            MathAccent.OverBrace, MathAccent.UnderBrace -> {
                // A brace of rules: a bar, ends turned towards the body, a point away from it.
                val over = accent == MathAccent.OverBrace
                val t = 0.05 * s
                val h = 0.22 * s
                val gap = 0.1 * s
                val bar = if (over) bh + gap + h / 2 else -(bd + gap + h / 2)
                val end = if (over) bh + gap else -(bd + gap + h / 2)
                val tip = if (over) bh + gap + h / 2 else -(bd + gap + h)
                val half = h / 2
                out.items.add(MathItem.Rule(0.0, bar - t / 2, inkW, t))
                for (x in listOf(0.0, inkW - t)) out.items.add(MathItem.Rule(x, end, t, half))
                out.items.add(MathItem.Rule((inkW - t) / 2, tip, t, half))
                if (over) out.h = bh + gap + h else out.d = bd + gap + h
            }
        }
        return out
    }

    fun leftRight(delims: List<Int>, parts: List<List<MathNode>>, env: Env): MathBox {
        val boxes = parts.map { list(it, env) }
        val h = boxes.fold(0.0) { a, b -> max(a, b.h) }
        val d = boxes.fold(0.0) { a, b -> max(a, b.d) }
        val height = delimHeight(h, d, env)
        val out = MathBox()
        for ((i, b) in boxes.withIndex()) {
            val delim = delims.getOrNull(i) ?: MathParse.NO_DELIM
            // `\middle`: a relation's space either side.
            if (i > 0) out.append(MathBox.kern(5.0 / 18 * env.size * 0.6))
            out.append(delimiter(delim, height, env))
            if (i > 0) out.append(MathBox.kern(5.0 / 18 * env.size * 0.6))
            out.append(b)
        }
        out.append(delimiter(delims.lastOrNull() ?: MathParse.NO_DELIM, height, env))
        return out
    }

    /**
     * How tall `\left`/`\right` delimiters must be around content [h] high and [d] deep (TeX's
     * \delimiterfactor and \delimitershortfall).
     */
    fun delimHeight(h: Double, d: Double, env: Env): Double {
        val axis = env.get(Sigma.axis)
        val dist = max(h - axis, d + axis)
        return max(dist / 500 * 901, 2 * dist - 0.5 * env.size)
    }

    /**
     * The delimiter [ch] at least [height] tall, centred on the maths axis: the font's own glyph at
     * the first size that's tall enough, or drawn.
     */
    fun delimiter(ch: Int, height: Double, env: Env): MathBox {
        val s = env.size
        if (ch == MathParse.NO_DELIM) return MathBox.kern(0.12 * s)
        val axis = env.get(Sigma.axis)
        val g = if (ch == '|'.code) 0x2223 else if (ch == 0x2016) 0x2225 else ch
        val faces = if (g == 0x2223 || g == 0x2225) listOf(MathFace.Main) else SURD_FACES
        var last: MathFace? = null
        for (face in faces) {
            val x = m(face, g) ?: continue
            last = face
            if ((x.h + x.d) * s >= height - 0.01) {
                val b = glyph(g, face, env)
                return b.shifted(axis - (b.h - b.d) / 2).also {
                    it.charBox = false
                    it.italic = 0.0
                }
            }
        }
        val top = axis + height / 2
        val bottom = axis - height / 2
        // Taller than any glyph: built from the pieces of the largest size, as TeX does.
        val pieces = when (ch) {
            '('.code -> intArrayOf(0x239B, 0x239C, 0x239C, 0x239D)
            ')'.code -> intArrayOf(0x239E, 0x239F, 0x239F, 0x23A0)
            '['.code -> intArrayOf(0x23A1, 0x23A2, 0x23A2, 0x23A3)
            ']'.code -> intArrayOf(0x23A4, 0x23A5, 0x23A5, 0x23A6)
            0x230A -> intArrayOf(0x23A2, 0x23A2, 0x23A2, 0x23A3)
            0x230B -> intArrayOf(0x23A5, 0x23A5, 0x23A5, 0x23A6)
            0x2308 -> intArrayOf(0x23A1, 0x23A2, 0x23A2, 0x23A2)
            0x2309 -> intArrayOf(0x23A4, 0x23A5, 0x23A5, 0x23A5)
            '{'.code -> intArrayOf(0x23A7, 0x23AA, 0x23A8, 0x23A9)
            '}'.code -> intArrayOf(0x23AB, 0x23AA, 0x23AC, 0x23AD)
            else -> null
        }
        if (pieces != null) return stacked(pieces, top, bottom, env)
        // Bars are straight: rules as long as they must be.
        val bars = if (ch == '|'.code) listOf(0.139) else if (ch == 0x2016) listOf(0.139, 0.361) else emptyList()
        if (bars.isNotEmpty()) {
            val t = 0.056 * s
            val w = (if (bars.size == 1) 0.278 else 0.5) * s
            return MathBox(w = w, h = top, d = -bottom, items = bars.mapTo(mutableListOf()) { MathItem.Rule(it * s - t / 2, bottom, t, height) })
        }
        // Nothing to build it from: the largest glyph there is.
        val face = last ?: return glyph(ch, MathFace.Main, env)
        val b = glyph(g, face, env)
        return b.shifted(axis - (b.h - b.d) / 2)
    }

    fun boxed(body: List<MathNode>, env: Env): MathBox {
        val b = list(body, env)
        val s = env.size
        val pad = 0.3 * s
        val t = 0.04 * s
        val w = b.w + 2 * (pad + t)
        val h = b.h + pad + t
        val d = b.d + pad + t
        val out = MathBox(w = w, h = h, d = d)
        out.put(b, pad + t, 0.0)
        out.items.add(MathItem.Frame(0.0, -d, w, h + d, t))
        return out
    }

    fun cancel(body: List<MathNode>, forward: Boolean, back: Boolean, env: Env): MathBox {
        val b = list(body, env)
        val s = env.size
        val over = 0.1 * s
        val y = -b.d - over * 0.5
        val w = b.w
        val h = b.h + b.d + over
        if (forward) b.items.add(MathItem.Strike(0.0, y, w, h, 0.045 * s, true))
        if (back) b.items.add(MathItem.Strike(0.0, y, w, h, 0.045 * s, false))
        b.charBox = false
        return b
    }

    /** A slash through [b] (`\not`). */
    fun not(b: MathBox, env: Env): MathBox {
        // The font's own `\not` slash: no width, drawn over a relation 0.778 em wide.
        val s = env.size
        val slash = sizedGlyph(0xE020, MathFace.Main, s)
        b.h = max(b.h, slash.h)
        b.d = max(b.d, slash.d)
        b.put(slash, (b.w - 0.778 * s) / 2, 0.0)
        b.charBox = false
        return b
    }

    fun xArrow(right: Boolean, over: List<MathNode>, under: List<MathNode>, env: Env): MathBox {
        val s = env.size
        val o = list(over, env.sup())
        val u = list(under, env.sub())
        val w = max(max(o.w, u.w) + 0.9 * s, 1.4 * s)
        val axis = env.get(Sigma.axis)
        val ah = 0.5 * s
        val out = MathBox(w = w, h = axis + ah / 2, d = max(ah / 2 - axis, 0.0))
        // The font's arrowhead (its shaft sits on the axis) and a rule for the rest.
        val t = 0.04 * s
        val head = sizedGlyph(if (right) 0x2192 else 0x2190, MathFace.Main, s)
        val from = if (right) 0.0 else 0.5 * s
        val to = if (right) w - 0.5 * s else w
        out.items.add(MathItem.Rule(from, axis - t / 2, to - from, t))
        out.put(head, if (right) w - s else 0.0, 0.0)
        if (o.w > 0) {
            val y = axis + ah / 2 + 0.111 * s + o.d
            out.h = max(out.h, y + o.h)
            out.put(o, (w - o.w) / 2, y)
        }
        if (u.w > 0) {
            val y = axis - ah / 2 - 0.111 * s - u.h
            out.d = max(out.d, -y + u.d)
            out.put(u, (w - u.w) / 2, y)
        }
        return out
    }

    fun array(array: MathArray, env: Env): MathBox {
        val s = env.size
        val kind = array.kind
        val cellEnv = when {
            kind == MathArray.Kind.Small -> env.with(MathStyle.Script)
            kind == MathArray.Kind.Matrix || (kind is MathArray.Kind.Cases && !kind.display) ->
                env.with(if (env.style == MathStyle.Display) MathStyle.Text else env.style)
            else -> env.with(MathStyle.Display)
        }
        val cellS = cellEnv.size
        val rows = array.rows.map { row ->
            row.mapIndexed { i, cell ->
                // `aligned`'s left-hand columns start with the relation they align on; set them as
                // if something came before it, so it keeps its space.
                if (kind == MathArray.Kind.Aligned && i % 2 == 1) {
                    list(listOf(MathNode.Group(emptyList())) + cell, cellEnv)
                } else {
                    list(cell, cellEnv)
                }
            }
        }
        val ncols = max(rows.maxOfOrNull { it.size } ?: 0, 1)
        val widths = DoubleArray(ncols)
        for (row in rows) for ((i, cell) in row.withIndex()) widths[i] = max(widths[i], cell.w)
        fun align(i: Int): MathArray.Align = when (kind) {
            MathArray.Kind.Aligned -> if (i % 2 == 0) MathArray.Align.Right else MathArray.Align.Left
            is MathArray.Kind.Cases -> MathArray.Align.Left
            else -> array.cols.getOrNull(i) ?: MathArray.Align.Center
        }
        // Space before column `i`.
        fun gap(i: Int): Double = if (i == 0) {
            0.0
        } else {
            when (kind) {
                MathArray.Kind.Small -> 0.5556 * cellS
                MathArray.Kind.Aligned -> if (i % 2 == 0) 1.0 * s else 0.0
                else -> 1.0 * s
            }
        }
        val stretch = if (kind == MathArray.Kind.Small) 0.5 else 1.0
        val jot = if (kind == MathArray.Kind.Aligned || kind == MathArray.Kind.Gathered) 0.3 * s else 0.0
        val strutH = 0.7 * 1.2 * stretch * s
        val strutD = 0.3 * 1.2 * stretch * s
        val heights = rows.map { row -> row.fold(strutH) { a, b -> max(a, b.h) } }
        val depths = rows.map { row -> row.fold(strutD) { a, b -> max(a, b.d) } }
        val total = heights.sum() + depths.sum() + jot * max(rows.size - 1, 0)
        val axis = env.get(Sigma.axis)
        val top = total / 2 + axis
        val outer = if (kind == MathArray.Kind.Matrix && array.colRules.isNotEmpty()) 0.5 * s else 0.0
        val xs = DoubleArray(ncols)
        var x = outer
        for (i in 0 until ncols) {
            x += gap(i)
            xs[i] = x
            x += widths[i]
        }
        val width = x + outer
        val out = MathBox(w = width, h = top, d = total - top)
        var y = top
        val rowTops = mutableListOf<Double>()
        for ((r, row) in rows.withIndex()) {
            if (r > 0) y -= jot
            rowTops.add(y)
            val baseline = y - heights[r]
            for ((i, cell) in row.withIndex()) {
                val cx = when (align(i)) {
                    MathArray.Align.Left -> xs[i]
                    MathArray.Align.Center -> xs[i] + (widths[i] - cell.w) / 2
                    MathArray.Align.Right -> xs[i] + widths[i] - cell.w
                }
                out.put(cell, cx, baseline)
            }
            y = baseline - depths[r]
        }
        rowTops.add(y)
        val t = 0.04 * s
        for (r in array.rowRules) if (r < rowTops.size) out.items.add(MathItem.Rule(0.0, rowTops[r] - t / 2, width, t))
        for (c in array.colRules) {
            val cx = if (c == 0) 0.0 else if (c >= ncols) width - t else xs[c] - gap(c) / 2 - t / 2
            out.items.add(MathItem.Rule(cx, -(total - top), t, total))
        }
        val l = array.left
        val r = array.right
        if (l == MathParse.NO_DELIM && r == MathParse.NO_DELIM) return out
        val height = delimHeight(out.h, out.d, env)
        val wrapped = if (l == MathParse.NO_DELIM) MathBox() else delimiter(l, height, env)
        if (kind is MathArray.Kind.Cases) wrapped.append(MathBox.kern(0.17 * s))
        wrapped.append(out)
        if (r != MathParse.NO_DELIM) wrapped.append(delimiter(r, height, env))
        return wrapped
    }
}
