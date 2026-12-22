package dev.trek.mobile.math

/** TeX's atom classes, which decide the space between neighbours. */
enum class MathClass { Ord, Op, Bin, Rel, Open, Close, Punct, Inner }

/** TeX's maths styles. */
enum class MathStyle { Display, Text, Script, ScriptScript }

/** A KaTeX font face. */
enum class MathFace {
    Main, MainBold, MainItalic, MainBoldItalic, MathItalic, MathBoldItalic, Ams, Caligraphic, Fraktur, Script, SansSerif,
    Typewriter, Size1, Size2, Size3, Size4;

    val italic: Boolean get() = this == MainItalic || this == MainBoldItalic || this == MathItalic || this == MathBoldItalic
}

/** A parsed piece of a formula. Characters are code points. */
sealed interface MathNode {
    /** One glyph. */
    data class Sym(val ch: Int, val face: MathFace, val cls: MathClass) : MathNode

    /** A run of text, set as one line (`\text{…}`, an operator's name). */
    data class Text(val text: String, val face: MathFace) : MathNode

    /** `{…}`: an ordinary atom. */
    data class Group(val body: List<MathNode>) : MathNode

    /**
     * A base with scripts. [limits]: set above and below (true), beside (false), or as the base
     * decides (null).
     */
    data class Scripts(val base: MathNode, val sup: List<MathNode>?, val sub: List<MathNode>?, val limits: Boolean?) : MathNode

    /** `\frac` and friends. [style]: forced (`\dfrac`, `\tfrac`); [delims]: `\binom`'s. */
    data class Frac(val num: List<MathNode>, val den: List<MathNode>, val rule: Boolean, val style: MathStyle?, val delims: List<Int>?) : MathNode

    data class Sqrt(val index: List<MathNode>?, val body: List<MathNode>) : MathNode

    /** A large operator (`\sum`, `\int`: [glyph]) or a named one (`\lim`, `\sin`: [name]). */
    data class Op(val glyph: Int?, val name: List<MathNode>, val limits: Boolean) : MathNode

    data class Accent(val accent: MathAccent, val body: List<MathNode>) : MathNode

    /** `\left( … \middle| … \right)`: the delimiters, the parts between them. */
    data class LeftRight(val delims: List<Int>, val parts: List<List<MathNode>>) : MathNode

    /** `\big(`, `\Bigg]`: a delimiter at a fixed size, 1 to 4 (0: `\middle`, while parsing). */
    data class Big(val delim: Int, val size: Int, val cls: MathClass) : MathNode

    /** Space, in ems (negative: back). */
    data class Space(val em: Double) : MathNode
    data class Boxed(val body: List<MathNode>) : MathNode

    /** The rest of a group in another style (`\displaystyle`). */
    data class Styled(val style: MathStyle, val body: List<MathNode>) : MathNode

    /** An environment: rows of cells. */
    data class Array(val array: MathArray) : MathNode
    data class Phantom(val body: List<MathNode>, val width: Boolean, val height: Boolean) : MathNode
    data class Cancel(val body: List<MathNode>, val forward: Boolean, val back: Boolean) : MathNode

    /** `\overset{over}{base}`, `\underset{under}{base}`, `\stackrel`. */
    data class Stack(val base: List<MathNode>, val over: List<MathNode>?, val under: List<MathNode>?) : MathNode

    /** `\xrightarrow[under]{over}`. */
    data class Arrow(val right: Boolean, val over: List<MathNode>, val under: List<MathNode>) : MathNode

    /** A slash through the next atom (`\not=`, `\neq`). */
    data class Not(val inner: MathNode) : MathNode

    /** The body as an atom of another class (`\mathrel{…}`). */
    data class Classed(val cls: MathClass, val body: List<MathNode>) : MathNode

    /** `\tag{…}`: shown after the formula, in parentheses. */
    data class Tag(val body: List<MathNode>) : MathNode

    /** A command Trek doesn't know, shown as written. */
    data class Unknown(val name: String) : MathNode

    /** `&` and `\\` outside an environment, for layout to set the formula as aligned rows. */
    data object Tab : MathNode
    data object Newline : MathNode

    /** Space, `&` or `\\`: not an atom scripts can sit on. */
    val isSpacing: Boolean get() = this is Space || this == Tab || this == Newline

    val hasUnknown: Boolean
        get() = when (this) {
            // `\hline` outside an array is harmless.
            is Unknown -> name != "\\hline"
            is Sym, is Text, is Space, is Big, Tab, Newline -> false
            is Group -> MathParse.hasUnknown(body)
            is Boxed -> MathParse.hasUnknown(body)
            is Styled -> MathParse.hasUnknown(body)
            is Phantom -> MathParse.hasUnknown(body)
            is Cancel -> MathParse.hasUnknown(body)
            is Classed -> MathParse.hasUnknown(body)
            is Tag -> MathParse.hasUnknown(body)
            is Accent -> MathParse.hasUnknown(body)
            is Scripts -> base.hasUnknown || MathParse.hasUnknown(sup.orEmpty()) || MathParse.hasUnknown(sub.orEmpty())
            is Frac -> MathParse.hasUnknown(num) || MathParse.hasUnknown(den)
            is Sqrt -> MathParse.hasUnknown(index.orEmpty()) || MathParse.hasUnknown(body)
            is Op -> MathParse.hasUnknown(name)
            is LeftRight -> parts.any { MathParse.hasUnknown(it) }
            is Array -> array.rows.any { row -> row.any { MathParse.hasUnknown(it) } }
            is Stack -> MathParse.hasUnknown(base) || MathParse.hasUnknown(over.orEmpty()) || MathParse.hasUnknown(under.orEmpty())
            is Arrow -> MathParse.hasUnknown(over) || MathParse.hasUnknown(under)
            is Not -> inner.hasUnknown
        }
}

sealed interface MathAccent {
    data class Glyph(val ch: Int) : MathAccent

    /** `\vec`: a small arrow. */
    data object Vec : MathAccent
    data object Hat : MathAccent
    data object Tilde : MathAccent
    data object Overline : MathAccent
    data object Underline : MathAccent
    data class OverArrow(val left: Boolean, val right: Boolean) : MathAccent
    data object OverBrace : MathAccent
    data object UnderBrace : MathAccent
}

data class MathArray(
    val rows: List<List<List<MathNode>>>,
    val cols: List<Align>,
    /** Vertical rules: before which column (`cols.size` for after the last). */
    val colRules: List<Int>,
    /** Horizontal rules: above which row (`rows.size` for below the last). */
    val rowRules: List<Int>,
    val kind: Kind,
    val left: Int,
    val right: Int,
) {
    enum class Align { Left, Center, Right }

    sealed interface Kind {
        /** `matrix`, `array`: centred cells, text style. */
        data object Matrix : Kind

        /** `smallmatrix`, `substack`: script style, tight. */
        data object Small : Kind

        /** `aligned`, `align`: right-left pairs, display style. */
        data object Aligned : Kind

        /** `gathered`, `equation`: centred rows, display style. */
        data object Gathered : Kind

        /** `cases`: left-aligned, a quad apart. */
        data class Cases(val display: Boolean) : Kind
    }
}

/** A math-mode symbol from KaTeX's table. */
data class MathSymbol(val ch: Int, val face: MathFace, val cls: MathClass, val italic: Boolean)

/**
 * TeX maths, as agents write it, into a tree [MathLayout] can set: Trek on iPhone's parser
 * (MathParse.swift, itself the desktop's math/parse.rs). Forgiving by design: a brace left open
 * closes at the end, a missing argument is empty, and a command Trek doesn't know becomes
 * [MathNode.Unknown], which the phone shows as the formula's source rather than guess.
 */
object MathParse {
    /** How deep groups may nest before the rest is shown as written. */
    const val MAX_DEPTH = 48

    /** Delimiter for "none" (`\left.`). */
    const val NO_DELIM = '.'.code

    /** Parse [tex] (maths mode). */
    fun parse(tex: String): List<MathNode> {
        // A line's end is a space to TeX, after a backslash too (`\` then a line break is `\ `).
        val oneLine = tex.replace("\r\n", " ").replace('\r', ' ').replace('\n', ' ')
        val p = Parser(oneLine.codePoints().toArray())
        val out = p.list(Stop.End).toMutableList()
        // A stray `}` ends a list early: show it and carry on.
        while (p.pos < p.src.size) {
            p.pos++
            out.add(MathNode.Unknown("}"))
            out.addAll(p.list(Stop.End))
        }
        return out
    }

    /** Whether [nodes] hold anything the parser didn't know (a command, a stray brace). */
    fun hasUnknown(nodes: List<MathNode>): Boolean = nodes.any { it.hasUnknown }

    /** Split an environment's body into rows (at `\\`) and cells (at `&`), noting `\hline`s. */
    fun rowsOf(body: List<MathNode>, kind: MathArray.Kind, cols: List<MathArray.Align>, delims: Pair<Int, Int>): MathArray {
        val rows = mutableListOf(mutableListOf(mutableListOf<MathNode>()))
        val rowRules = mutableListOf<Int>()
        for (node in body) {
            when {
                node == MathNode.Tab -> rows.last().add(mutableListOf())
                node == MathNode.Newline -> rows.add(mutableListOf(mutableListOf()))
                node is MathNode.Unknown && node.name == "\\hline" -> {
                    val at = rows.size - 1
                    val last = rows[at]
                    rowRules.add(if (last.size == 1 && last[0].isEmpty()) at else at + 1)
                }
                else -> rows.last().last().add(node)
            }
        }
        // A trailing `\\` leaves an empty row.
        val last = rows.last()
        if (rows.size > 1 && last.size == 1 && last[0].isEmpty()) rows.removeAt(rows.size - 1)
        return MathArray(rows, cols, emptyList(), rowRules.map { minOf(it, rows.size) }, kind, delims.first, delims.second)
    }

    /** Math-mode symbols from KaTeX's table, by command or character. */
    val symbols: Map<String, MathSymbol> by lazy {
        val out = HashMap<String, MathSymbol>()
        for (line in MathTables.SYMBOLS.trim('\n').split('\n')) {
            val f = line.split('\t')
            if (f.size != 5) continue
            val code = f[1].toIntOrNull(16) ?: continue
            val cls = MathClass.entries.firstOrNull { it.name == f[3] } ?: MathClass.Ord
            out[f[0]] = MathSymbol(code, if (f[2] == "A") MathFace.Ams else MathFace.Main, cls, f[4] == "1")
        }
        out
    }
}

/** The font letters and digits are set in. */
private enum class MathFont { Normal, Roman, Bold, Italic, Blackboard, Calligraphic, Fraktur, Script, Sans, Mono, BoldSymbol }

private enum class Stop {
    /** The end of the text, or a `}` that isn't ours. */
    End,

    /** `}`. */
    Brace,

    /** `]` at this nesting level (an optional argument). */
    Bracket,

    /** `\right`. */
    Right,

    /** `\end`. */
    EndEnv,
}

private fun isAlpha(c: Int): Boolean = c in 'a'.code..'z'.code || c in 'A'.code..'Z'.code

private fun isDigit(c: Int): Boolean = c in '0'.code..'9'.code

/** Unicode's White_Space, as Swift and Rust read it (Java's leaves the no-break spaces out). */
private fun isSpace(c: Int): Boolean =
    c in 0x9..0xD || c == 0x20 || c == 0x85 || c == 0xA0 || c == 0x1680 || c in 0x2000..0x200A ||
        c == 0x2028 || c == 0x2029 || c == 0x202F || c == 0x205F || c == 0x3000

private fun str(c: Int): String = String(Character.toChars(c))

private class Parser(val src: IntArray, var depth: Int = 0) {
    var pos = 0
    var font = MathFont.Normal

    fun peek(offset: Int = 0): Int? = src.getOrNull(pos + offset)

    fun peekIs(c: Char, offset: Int = 0): Boolean = peek(offset) == c.code

    fun bump(): Int? {
        val c = peek() ?: return null
        pos++
        return c
    }

    fun skipSpace() {
        while (peek()?.let(::isSpace) == true) pos++
    }

    /** A control sequence's name, after its backslash (letters, or one other character). */
    fun commandName(): String {
        val n = StringBuilder()
        while (peek()?.let(::isAlpha) == true) n.appendCodePoint(src[pos++])
        if (n.isNotEmpty()) {
            var name = n.toString()
            // `\operatorname*`, `\hspace*`, `\tag*`.
            if (peekIs('*') && (name == "operatorname" || name == "hspace" || name == "tag")) {
                pos++
                name += "*"
            }
            skipSpace()
            return name
        }
        return bump()?.let(::str) ?: ""
    }

    /** Whether the next thing is `\name`, without consuming it. */
    fun atCommand(name: String): Boolean {
        if (!peekIs('\\') || pos + 1 + name.length > src.size) return false
        for (i in name.indices) if (src[pos + 1 + i] != name[i].code) return false
        return peek(1 + name.length)?.let(::isAlpha) != true
    }

    fun list(stop: Stop): List<MathNode> {
        depth++
        try {
            return if (depth > MathParse.MAX_DEPTH) restAsText() else listInner(stop)
        } finally {
            depth--
        }
    }

    /** Too deep to be maths: the rest as written. */
    fun restAsText(): List<MathNode> {
        val rest = string(pos, src.size)
        pos = src.size
        return listOf(MathNode.Text(rest, MathFace.Main))
    }

    fun listInner(stop: Stop): List<MathNode> {
        val out = mutableListOf<MathNode>()
        val saved = font
        try {
            while (true) {
                skipSpace()
                val c = peek() ?: break
                when {
                    c == '}'.code -> {
                        if (stop == Stop.Brace) pos++
                        return out
                    }
                    c == ']'.code && stop == Stop.Bracket -> {
                        pos++
                        return out
                    }
                    c == '^'.code || c == '_'.code -> {
                        pos++
                        val a = arg()
                        attach(out, c == '^'.code, a)
                    }
                    c == '\''.code -> {
                        val primes = mutableListOf<MathNode>()
                        while (peekIs('\'')) {
                            pos++
                            primes.add(MathNode.Sym(0x2032, MathFace.Main, MathClass.Ord))
                        }
                        attach(out, true, primes)
                    }
                    c == '\\'.code -> {
                        if (stop == Stop.Right && atCommand("right")) return out
                        if (stop == Stop.EndEnv && atCommand("end")) return out
                        pos++
                        val name = commandName()
                        // Infix fractions take everything before and after them in the group.
                        val infix: Pair<Boolean, List<Int>?>? = when (name) {
                            "over" -> true to null
                            "atop" -> false to null
                            "choose" -> false to listOf('('.code, ')'.code)
                            "brack" -> false to listOf('['.code, ']'.code)
                            "brace" -> false to listOf('{'.code, '}'.code)
                            else -> null
                        }
                        if (infix != null) {
                            val num = out.toList()
                            val den = list(stop)
                            return listOf(MathNode.Frac(num, den, infix.first, null, infix.second))
                        }
                        val style = styleSwitch(name)
                        if (style != null) {
                            val body = list(stop)
                            out.add(MathNode.Styled(style, body))
                            return out
                        }
                        val f = fontSwitch(name)
                        if (f != null) {
                            font = f
                            continue
                        }
                        when (name) {
                            // `\color{red}`: the rest of the group, in the text's own colour.
                            "color" -> argText()
                            "limits", "nolimits", "displaylimits" -> setLimits(out, name == "limits")
                            "not" -> {
                                val next = atom()
                                out.add(MathNode.Not(next.firstOrNull() ?: MathNode.Group(emptyList())))
                            }
                            else -> out.addAll(command(name))
                        }
                    }
                    c == '{'.code -> {
                        pos++
                        out.add(MathNode.Group(list(Stop.Brace)))
                    }
                    c == '&'.code -> {
                        pos++
                        out.add(MathNode.Tab)
                    }
                    c == '~'.code -> {
                        pos++
                        out.add(MathNode.Space(0.25))
                    }
                    else -> {
                        pos++
                        out.add(symbol(c))
                    }
                }
            }
            return out
        } finally {
            font = saved
        }
    }

    /** One argument: a group, or a single token. */
    fun arg(): List<MathNode> {
        skipSpace()
        return when (peek()) {
            null, '}'.code, '&'.code -> emptyList()
            '{'.code -> {
                pos++
                list(Stop.Brace)
            }
            else -> atom()
        }
    }

    /** One token as nodes: a symbol, a group, or a command with its arguments. */
    fun atom(): List<MathNode> {
        skipSpace()
        val c = peek()
        return when (c) {
            null, '}'.code -> emptyList()
            '{'.code -> {
                pos++
                listOf(MathNode.Group(list(Stop.Brace)))
            }
            '\\'.code -> {
                pos++
                val name = commandName()
                // `\frac\frac\frac…` takes its arguments through here, never through `list`.
                depth++
                try {
                    if (depth > MathParse.MAX_DEPTH) restAsText() else command(name)
                } finally {
                    depth--
                }
            }
            else -> {
                pos++
                listOf(symbol(c))
            }
        }
    }

    /** An argument read as plain text: a colour name, an environment name, a column spec. */
    fun argText(): String {
        skipSpace()
        val c = peek()
        if (c == '{'.code) {
            pos++
            val start = pos
            var level = 0
            while (true) {
                val d = bump() ?: break
                if (d == '{'.code) {
                    level++
                } else if (d == '}'.code) {
                    if (level == 0) return string(start, pos - 1)
                    level--
                }
            }
            return string(start, src.size)
        }
        if (c != null && c != '}'.code) {
            pos++
            return str(c)
        }
        return ""
    }

    fun string(from: Int, to: Int): String = String(src, from, to - from)

    /** `[…]`, when it comes next: an optional argument. */
    fun optional(): List<MathNode>? {
        skipSpace()
        if (!peekIs('[')) return null
        pos++
        return list(Stop.Bracket)
    }

    /** A delimiter after `\left`, `\big` and the like. */
    fun delim(): Int {
        skipSpace()
        val c = peek() ?: return MathParse.NO_DELIM
        pos++
        return when (c) {
            '\\'.code -> delimNamed(commandName()) ?: MathParse.NO_DELIM
            '<'.code -> 0x27E8
            '>'.code -> 0x27E9
            else -> c
        }
    }

    /** Text-mode content: `\text{…}`'s argument, with `$…$` inside it back in maths. */
    fun textArg(face: MathFace): List<MathNode> {
        skipSpace()
        if (!peekIs('{')) return bump()?.let { listOf(MathNode.Text(str(it), face)) } ?: emptyList()
        pos++
        depth++
        try {
            return if (depth > MathParse.MAX_DEPTH) restAsText() else textInner(face)
        } finally {
            depth--
        }
    }

    fun textInner(face: MathFace): List<MathNode> {
        val out = mutableListOf<MathNode>()
        val run = StringBuilder()
        fun flush() {
            if (run.isNotEmpty()) {
                out.add(MathNode.Text(run.toString(), face))
                run.clear()
            }
        }
        while (true) {
            val c = bump() ?: break
            when {
                c == '}'.code -> {
                    flush()
                    return out
                }
                c == '{'.code -> {
                    flush()
                    depth++
                    val inner = if (depth > MathParse.MAX_DEPTH) restAsText() else textInner(face)
                    depth--
                    out.addAll(inner)
                }
                c == '$'.code -> {
                    flush()
                    val start = pos
                    var end = start
                    while (end < src.size && src[end] != '$'.code) end++
                    val sub = Parser(src.copyOfRange(start, end), depth)
                    out.add(MathNode.Group(sub.list(Stop.End)))
                    pos = minOf(end + 1, src.size)
                }
                c == '\\'.code -> when (val name = commandName()) {
                    "$", "%", "&", "#", "_", "{", "}" -> run.append(name)
                    " ", ",", ";", ":" -> run.append(' ')
                    "textbackslash" -> run.append('\\')
                    "textbf", "bf", "textit", "it", "emph", "texttt", "textrm", "textup", "textnormal", "textsf" -> {
                        flush()
                        val bold = name == "textbf" || name == "bf"
                        val italic = name == "textit" || name == "it" || name == "emph"
                        val inner = when {
                            (bold && face == MathFace.MainItalic) || (italic && face == MathFace.MainBold) -> MathFace.MainBoldItalic
                            bold -> MathFace.MainBold
                            italic -> MathFace.MainItalic
                            name == "texttt" -> MathFace.Typewriter
                            name == "textsf" -> MathFace.SansSerif
                            else -> MathFace.Main
                        }
                        out.addAll(textArg(inner))
                    }
                    "ldots", "dots", "textellipsis" -> run.append('…')
                    "quad" -> run.append('\u2003')
                    "qquad" -> run.append("\u2003\u2003")
                    "" -> run.append('\\')
                    else -> {
                        flush()
                        out.add(MathNode.Unknown(name))
                    }
                }
                c == '~'.code -> run.append('\u00A0')
                isSpace(c) -> if (!run.endsWith(" ")) run.append(' ')
                c == '-'.code && peekIs('-') && peekIs('-', 1) -> {
                    pos += 2
                    run.append('—')
                }
                c == '-'.code && peekIs('-') -> {
                    pos++
                    run.append('–')
                }
                c == '`'.code && peekIs('`') -> {
                    pos++
                    run.append('“')
                }
                c == '\''.code && peekIs('\'') -> {
                    pos++
                    run.append('”')
                }
                c == '`'.code -> run.append('‘')
                c == '\''.code -> run.append('’')
                else -> run.appendCodePoint(c)
            }
        }
        flush()
        return out
    }

    /** A character in maths mode. */
    fun symbol(c: Int): MathNode {
        if (isAlpha(c) || isDigit(c)) return letter(c, font)
        MathParse.symbols[str(c)]?.let { return sym(it.ch, it.face, it.cls, it.italic, font) }
        return when (c) {
            '%'.code, '#'.code -> MathNode.Sym(c, MathFace.Main, MathClass.Ord)
            '|'.code -> MathNode.Sym(0x2223, MathFace.Main, MathClass.Ord)
            // Anything else (accented letters, CJK) from the system's fonts.
            else -> MathNode.Text(str(c), MathFace.Main)
        }
    }

    private fun space(em: Double) = listOf(MathNode.Space(em))

    fun command(name: String): List<MathNode> {
        when (name) {
            "" -> return listOf(MathNode.Unknown("\\"))
            "\\", "newline", "cr" -> {
                // `\\[2pt]`: the extra space doesn't matter here.
                val save = pos
                if (optional() == null) pos = save
                return listOf(MathNode.Newline)
            }
            "frac", "dfrac", "tfrac", "cfrac" -> {
                val num = arg()
                val den = arg()
                val style = when (name) {
                    "dfrac", "cfrac" -> MathStyle.Display
                    "tfrac" -> MathStyle.Text
                    else -> null
                }
                return listOf(MathNode.Frac(num, den, true, style, null))
            }
            "binom", "dbinom", "tbinom" -> {
                val num = arg()
                val den = arg()
                val style = when (name) {
                    "dbinom" -> MathStyle.Display
                    "tbinom" -> MathStyle.Text
                    else -> null
                }
                return listOf(MathNode.Frac(num, den, false, style, listOf('('.code, ')'.code)))
            }
            "genfrac" -> {
                val left = argText()
                val right = argText()
                val thickness = argText()
                val style = argText()
                val num = arg()
                val den = arg()
                fun d(s: String): Int =
                    delimNamed(s.trimStart('\\')) ?: (if (s.isEmpty()) null else s.codePointAt(0)) ?: MathParse.NO_DELIM
                val delims = if (left.isNotEmpty() || right.isNotEmpty()) listOf(d(left), d(right)) else null
                val forced = when (style.trim()) {
                    "0" -> MathStyle.Display
                    "1" -> MathStyle.Text
                    "2" -> MathStyle.Script
                    "3" -> MathStyle.ScriptScript
                    else -> null
                }
                return listOf(MathNode.Frac(num, den, !thickness.trim().startsWith("0"), forced, delims))
            }
            "sqrt" -> {
                val index = optional()
                val body = arg()
                return listOf(MathNode.Sqrt(index, body))
            }
            "text", "textrm", "textnormal", "textup", "textmd", "mbox", "hbox", "mathrm_text" -> return listOf(MathNode.Group(textArg(MathFace.Main)))
            "textbf" -> return listOf(MathNode.Group(textArg(MathFace.MainBold)))
            "textit", "emph", "textsl" -> return listOf(MathNode.Group(textArg(MathFace.MainItalic)))
            "texttt" -> return listOf(MathNode.Group(textArg(MathFace.Typewriter)))
            "textsf" -> return listOf(MathNode.Group(textArg(MathFace.SansSerif)))
            "fbox" -> return listOf(MathNode.Boxed(textArg(MathFace.Main)))
            "boxed" -> return listOf(MathNode.Boxed(listOf(MathNode.Styled(MathStyle.Display, arg()))))
            "operatorname", "operatorname*", "mathop" -> {
                val saved = font
                if (name != "mathop") font = MathFont.Roman
                val body = arg()
                font = saved
                return listOf(MathNode.Op(null, body, name != "operatorname"))
            }
            "mathbin", "mathrel", "mathord", "mathopen", "mathclose", "mathpunct", "mathinner" -> {
                val cls = when (name) {
                    "mathbin" -> MathClass.Bin
                    "mathrel" -> MathClass.Rel
                    "mathopen" -> MathClass.Open
                    "mathclose" -> MathClass.Close
                    "mathpunct" -> MathClass.Punct
                    "mathinner" -> MathClass.Inner
                    else -> MathClass.Ord
                }
                return listOf(MathNode.Classed(cls, arg()))
            }
            "left" -> {
                val delims = mutableListOf(delim())
                val parts = mutableListOf(mutableListOf<MathNode>())
                // `\middle` arrives as a marker in the list.
                for (node in list(Stop.Right)) {
                    if (node is MathNode.Big && node.size == 0) {
                        parts.add(mutableListOf())
                        delims.add(node.delim)
                    } else {
                        parts.last().add(node)
                    }
                }
                if (atCommand("right")) {
                    pos += 6
                    delims.add(delim())
                } else {
                    delims.add(MathParse.NO_DELIM)
                }
                return listOf(MathNode.LeftRight(delims, parts))
            }
            "middle" -> return listOf(MathNode.Big(delim(), 0, MathClass.Rel))
            // A `\right` with no `\left`: its delimiter, as written.
            "right" -> return listOf(MathNode.Sym(delim(), MathFace.Main, MathClass.Close))
            "big", "Big", "bigg", "Bigg", "bigl", "Bigl", "biggl", "Biggl", "bigr", "Bigr", "biggr", "Biggr", "bigm", "Bigm", "biggm", "Biggm" -> {
                val size = when (name.trimEnd('l', 'r', 'm')) {
                    "big" -> 1
                    "Big" -> 2
                    "bigg" -> 3
                    else -> 4
                }
                val cls = when (name.last()) {
                    'l' -> MathClass.Open
                    'r' -> MathClass.Close
                    'm' -> MathClass.Rel
                    else -> MathClass.Ord
                }
                return listOf(MathNode.Big(delim(), size, cls))
            }
            ",", "thinspace" -> return space(3.0 / 18)
            ":", ">", "medspace" -> return space(4.0 / 18)
            ";", "thickspace" -> return space(5.0 / 18)
            "!", "negthinspace" -> return space(-3.0 / 18)
            "negmedspace" -> return space(-4.0 / 18)
            "negthickspace" -> return space(-5.0 / 18)
            " ", "space", "nobreakspace" -> return space(0.25)
            "enspace" -> return space(0.5)
            "quad" -> return space(1.0)
            "qquad" -> return space(2.0)
            "hspace", "hspace*" -> return space(dimension(argText()))
            "kern", "mkern", "hskip", "mskip", "mspace" -> return space(dimension(if (peekIs('{')) argText() else dimensionText()))
            "displaystyle", "textstyle", "scriptstyle", "scriptscriptstyle" -> return emptyList()
            "hat", "widehat", "check", "widecheck", "tilde", "widetilde", "bar", "overline", "underline", "vec", "dot", "ddot", "dddot", "acute",
            "grave", "breve", "mathring", "overrightarrow", "overleftarrow", "overleftrightarrow", "overbrace", "underbrace" -> {
                val accent: MathAccent = when (name) {
                    "hat" -> MathAccent.Glyph(0x2C6)
                    "check", "widecheck" -> MathAccent.Glyph(0x2C7)
                    "tilde" -> MathAccent.Glyph(0x2DC)
                    "bar" -> MathAccent.Glyph(0x2C9)
                    "dot" -> MathAccent.Glyph(0x2D9)
                    "ddot" -> MathAccent.Glyph(0xA8)
                    "dddot" -> MathAccent.Glyph(0x20DB)
                    "acute" -> MathAccent.Glyph(0x2CA)
                    "grave" -> MathAccent.Glyph(0x2CB)
                    "breve" -> MathAccent.Glyph(0x2D8)
                    "mathring" -> MathAccent.Glyph(0x2DA)
                    "widehat" -> MathAccent.Hat
                    "widetilde" -> MathAccent.Tilde
                    "vec" -> MathAccent.Vec
                    "overline" -> MathAccent.Overline
                    "underline" -> MathAccent.Underline
                    "overrightarrow" -> MathAccent.OverArrow(left = false, right = true)
                    "overleftarrow" -> MathAccent.OverArrow(left = true, right = false)
                    "overleftrightarrow" -> MathAccent.OverArrow(left = true, right = true)
                    "overbrace" -> MathAccent.OverBrace
                    else -> MathAccent.UnderBrace
                }
                val node = MathNode.Accent(accent, arg())
                // A brace takes its label as a script set above or below it.
                return if (accent == MathAccent.OverBrace || accent == MathAccent.UnderBrace) {
                    listOf(MathNode.Scripts(node, null, null, true))
                } else {
                    listOf(node)
                }
            }
            "phantom", "hphantom", "vphantom" -> return listOf(MathNode.Phantom(arg(), name != "vphantom", name != "hphantom"))
            "mathstrut" -> return listOf(MathNode.Phantom(listOf(symbol('('.code)), width = false, height = true))
            "smash" -> {
                optional()
                return listOf(MathNode.Group(arg()))
            }
            "cancel", "bcancel", "xcancel", "sout" ->
                return listOf(MathNode.Cancel(arg(), name != "bcancel", name == "bcancel" || name == "xcancel"))
            "overset", "stackrel" -> {
                val over = arg()
                val base = arg()
                val stack = MathNode.Stack(base, over, null)
                return listOf(if (name == "stackrel") MathNode.Classed(MathClass.Rel, listOf(stack)) else stack)
            }
            "underset" -> {
                val under = arg()
                val base = arg()
                return listOf(MathNode.Stack(base, null, under))
            }
            "xrightarrow", "xleftarrow", "xLeftarrow", "xRightarrow", "xleftrightarrow", "xmapsto" -> {
                val under = optional() ?: emptyList()
                val over = arg()
                return listOf(MathNode.Classed(MathClass.Rel, listOf(MathNode.Arrow(!name.contains("left"), over, under))))
            }
            "textcolor", "colorbox" -> {
                argText()
                return listOf(MathNode.Group(if (name == "colorbox") textArg(MathFace.Main) else arg()))
            }
            "pmod" -> {
                val a = arg()
                return listOf(
                    MathNode.Group(
                        listOf(MathNode.Space(1.0), symbol('('.code), MathNode.Text("mod", MathFace.Main), MathNode.Space(6.0 / 18)) + a + symbol(')'.code),
                    ),
                )
            }
            "pod" -> {
                val a = arg()
                return listOf(MathNode.Group(listOf(MathNode.Space(1.0), symbol('('.code)) + a + symbol(')'.code)))
            }
            "bmod" -> return listOf(MathNode.Classed(MathClass.Bin, listOf(MathNode.Text("mod", MathFace.Main))))
            "mod" -> return listOf(MathNode.Group(listOf(MathNode.Space(1.0), MathNode.Text("mod", MathFace.Main), MathNode.Space(6.0 / 18))))
            "tag", "tag*" -> return listOf(MathNode.Tag(textArg(MathFace.Main)))
            "label", "ref", "eqref" -> {
                val text = argText()
                return if (name == "label") emptyList() else listOf(MathNode.Text("($text)", MathFace.Main))
            }
            "hline", "hdashline" -> return listOf(MathNode.Unknown("\\hline"))
            "nonumber", "notag", "allowbreak", "nobreak", "relax", "displaybreak", "strut" -> return emptyList()
            "substack" -> return listOf(
                MathNode.Array(
                    MathParse.rowsOf(arg(), MathArray.Kind.Small, listOf(MathArray.Align.Center), MathParse.NO_DELIM to MathParse.NO_DELIM),
                ),
            )
            "begin" -> return environment()
            // An `\end` with no `\begin`.
            "end" -> return listOf(MathNode.Unknown("\\end{${argText()}}"))
            "neq", "ne" -> return listOf(MathNode.Not(MathNode.Sym('='.code, MathFace.Main, MathClass.Rel)))
            "notin" -> return listOf(MathNode.Not(MathNode.Sym(0x2208, MathFace.Main, MathClass.Rel)))
            "implies", "impliedby", "iff" -> {
                val c = when (name) {
                    "implies" -> 0x27F9
                    "impliedby" -> 0x27F8
                    else -> 0x27FA
                }
                return listOf(MathNode.Space(5.0 / 18), MathNode.Sym(c, MathFace.Main, MathClass.Rel), MathNode.Space(5.0 / 18))
            }
            "dots", "dotsc", "dotso", "ldots", "mathellipsis" -> return listOf(MathNode.Sym(0x2026, MathFace.Main, MathClass.Inner))
            "cdots", "dotsb", "dotsm", "dotsi" -> return listOf(MathNode.Sym(0x22EF, MathFace.Main, MathClass.Inner))
            "vdots" -> return listOf(MathNode.Sym(0x22EE, MathFace.Main, MathClass.Ord))
            "colon" -> return listOf(MathNode.Sym(':'.code, MathFace.Main, MathClass.Punct))
            "R", "N", "Z", "Q", "C", "Reals", "Complex", "natnums", "reals", "Bbbk" -> {
                val c = when (name) {
                    "Reals", "reals" -> 'R'
                    "Complex" -> 'C'
                    "natnums" -> 'N'
                    "Bbbk" -> 'k'
                    else -> name[0]
                }
                return listOf(MathNode.Sym(c.code, MathFace.Ams, MathClass.Ord))
            }
            "lt" -> return listOf(MathNode.Sym('<'.code, MathFace.Main, MathClass.Rel))
            "gt" -> return listOf(MathNode.Sym('>'.code, MathFace.Main, MathClass.Rel))
            "argmax", "argmin" ->
                return listOf(MathNode.Op(null, listOf(MathNode.Text("arg\u2009${name.drop(3)}", MathFace.Main)), true))
            else -> {
                namedOperator(name)?.let {
                    return listOf(MathNode.Op(null, listOf(MathNode.Text(it, MathFace.Main)), name in LIMIT_OPERATORS))
                }
                fontCommand(name)?.let {
                    val saved = font
                    font = it
                    val body = arg()
                    font = saved
                    return listOf(MathNode.Group(body))
                }
                MathParse.symbols["\\$name"]?.let { s ->
                    if (s.cls == MathClass.Op) return listOf(MathNode.Op(s.ch, emptyList(), s.ch !in 0x222B..0x2233))
                    return listOf(sym(s.ch, s.face, s.cls, s.italic, font))
                }
                delimNamed(name)?.let { return listOf(MathNode.Sym(it, MathFace.Main, MathClass.Ord)) }
                return listOf(MathNode.Unknown("\\$name"))
            }
        }
    }

    /** A TeX dimension written without braces (`\kern 3mu`, `\mkern-2mu`). */
    fun dimensionText(): String {
        skipSpace()
        val start = pos
        while (peek()?.let { isDigit(it) || it == '.'.code || it == '-'.code || it == '+'.code || it == ' '.code } == true) pos++
        var unit = 0
        while (unit < 2 && peek()?.let(::isAlpha) == true) {
            pos++
            unit++
        }
        return string(start, pos)
    }

    fun environment(): List<MathNode> {
        val env = argText()
        val base = env.trimEnd('*')
        var spec: String? = null
        if (base == "array" || base == "subarray" || base == "alignat" || base == "alignedat") spec = argText()
        val body = list(Stop.EndEnv).toMutableList()
        if (atCommand("end")) {
            pos += 4
            argText()
        }
        val none = MathParse.NO_DELIM
        var kind: MathArray.Kind = MathArray.Kind.Matrix
        var delims = none to none
        var cols = emptyList<MathArray.Align>()
        val twoLeft = listOf(MathArray.Align.Left, MathArray.Align.Left)
        fun pair(l: Char, r: Char) = l.code to r.code
        when (base) {
            "matrix" -> {}
            "pmatrix" -> delims = pair('(', ')')
            "bmatrix" -> delims = pair('[', ']')
            "Bmatrix" -> delims = pair('{', '}')
            "vmatrix" -> delims = pair('|', '|')
            "Vmatrix" -> delims = 0x2016 to 0x2016
            "smallmatrix" -> kind = MathArray.Kind.Small
            "cases", "dcases" -> {
                kind = MathArray.Kind.Cases(display = base == "dcases")
                delims = '{'.code to none
                cols = twoLeft
            }
            "rcases" -> {
                kind = MathArray.Kind.Cases(display = false)
                delims = none to '}'.code
                cols = twoLeft
            }
            "aligned", "align", "alignat", "alignedat", "split", "eqnarray", "flalign" -> kind = MathArray.Kind.Aligned
            "gathered", "gather", "equation", "multline", "displaymath", "math" -> {
                kind = MathArray.Kind.Gathered
                cols = listOf(MathArray.Align.Center)
            }
            "array", "subarray" -> {
                kind = if (base == "subarray") MathArray.Kind.Small else MathArray.Kind.Matrix
                cols = columnSpec(spec ?: "c").first
            }
        }
        if (base == "eqnarray") body.removeAll { it is MathNode.Tag }
        var array = MathParse.rowsOf(body, kind, cols, delims)
        if (base == "array") array = array.copy(colRules = columnSpec(spec ?: "c").second)
        return listOf(MathNode.Array(array))
    }
}

private val LIMIT_OPERATORS =
    setOf("lim", "liminf", "limsup", "max", "min", "sup", "inf", "det", "gcd", "Pr", "injlim", "projlim", "varliminf", "varlimsup")

/** Columns of an `array` spec (`{c|cc}`), and where its vertical rules go. */
private fun columnSpec(spec: String): Pair<List<MathArray.Align>, List<Int>> {
    val cols = mutableListOf<MathArray.Align>()
    val rules = mutableListOf<Int>()
    var i = 0
    while (i < spec.length) {
        when (val c = spec[i++]) {
            'l' -> cols.add(MathArray.Align.Left)
            'c' -> cols.add(MathArray.Align.Center)
            'r' -> cols.add(MathArray.Align.Right)
            '|' -> rules.add(cols.size)
            'p', 'm', 'b', '@', '>', '<' -> {
                // A braced argument follows; `p{…}` is a left-aligned column.
                var depth = 0
                while (i < spec.length) {
                    val d = spec[i++]
                    if (d == '{') {
                        depth++
                    } else if (d == '}') {
                        depth--
                        if (depth <= 0) break
                    }
                }
                if (c == 'p' || c == 'm' || c == 'b') cols.add(MathArray.Align.Left)
            }
        }
    }
    return cols to rules
}

/** A TeX length in ems (`3mu`, `1em`, `2pt`, `0.5ex`). */
private fun dimension(text: String): Double {
    val t = text.replace(" ", "")
    var split = t.indexOfFirst { it in 'a'..'z' || it in 'A'..'Z' }
    if (split < 0) split = t.length
    val number = t.substring(0, split)
    val value = if (number.all { it in "0123456789.+-" }) number.toDoubleOrNull() ?: 0.0 else 0.0
    val em = when (t.substring(split)) {
        "em" -> 1.0
        "ex" -> 0.431
        "mu" -> 1.0 / 18
        "pt" -> 0.1
        "pc" -> 1.2
        "px" -> 0.1 * 0.75
        "bp" -> 0.1 * 72.27 / 72
        "mm" -> 0.1 * 2.845
        "cm" -> 0.1 * 28.45
        "in" -> 0.1 * 72.27
        else -> 0.1
    }
    return (value * em).coerceIn(-20.0, 20.0)
}

/** `^` or `_` on the last atom of [out] (or on nothing). */
private fun attach(out: MutableList<MathNode>, sup: Boolean, arg: List<MathNode>) {
    var base: MathNode = MathNode.Group(emptyList())
    when (val node = out.removeLastOrNull()) {
        is MathNode.Scripts -> {
            // `x^a_b`, `x_b^a`, `x'^2`: one set of scripts. A second of the same kind starts a new
            // atom, as TeX would complain and show it anyway.
            val taken = if (sup) node.sup != null else node.sub != null
            val primes = node.sup?.all { it is MathNode.Sym && it.ch == 0x2032 } ?: false
            if (!taken || (sup && primes)) {
                out.add(
                    if (sup) node.copy(sup = node.sup.orEmpty() + arg) else node.copy(sub = arg),
                )
                return
            }
            out.add(node)
        }
        null -> {}
        // Scripts on space or a line break go on nothing, after it.
        else -> if (node.isSpacing) out.add(node) else base = node
    }
    out.add(MathNode.Scripts(base, if (sup) arg else null, if (sup) null else arg, null))
}

/** `\limits` or `\nolimits` after an operator. */
private fun setLimits(out: MutableList<MathNode>, on: Boolean) {
    when (val last = out.lastOrNull()) {
        is MathNode.Op -> out[out.size - 1] = last.copy(limits = on)
        is MathNode.Scripts -> out[out.size - 1] = last.copy(limits = on)
        else -> {}
    }
}

private fun styleSwitch(name: String): MathStyle? = when (name) {
    "displaystyle" -> MathStyle.Display
    "textstyle" -> MathStyle.Text
    "scriptstyle" -> MathStyle.Script
    "scriptscriptstyle" -> MathStyle.ScriptScript
    else -> null
}

/** Old-style switches that change the font for the rest of the group. */
private fun fontSwitch(name: String): MathFont? = when (name) {
    "rm" -> MathFont.Roman
    "bf" -> MathFont.Bold
    "it" -> MathFont.Italic
    "cal" -> MathFont.Calligraphic
    "sf" -> MathFont.Sans
    "tt" -> MathFont.Mono
    else -> null
}

/** Commands that set their argument in another font. */
private fun fontCommand(name: String): MathFont? = when (name) {
    "mathrm", "mathup" -> MathFont.Roman
    "mathbf", "bold", "mathbfup" -> MathFont.Bold
    "mathit" -> MathFont.Italic
    "mathbb", "Bbb", "mathds" -> MathFont.Blackboard
    "mathcal" -> MathFont.Calligraphic
    "mathfrak", "frak" -> MathFont.Fraktur
    "mathscr" -> MathFont.Script
    "mathsf", "mathsfup" -> MathFont.Sans
    "mathtt" -> MathFont.Mono
    "boldsymbol", "bm", "pmb", "mathbfit" -> MathFont.BoldSymbol
    "mathnormal" -> MathFont.Normal
    else -> null
}

/** Upright operator names: their text. */
private fun namedOperator(name: String): String? = when (name) {
    "sin", "cos", "tan", "cot", "sec", "csc", "arcsin", "arccos", "arctan", "arctg", "arcctg", "sinh", "cosh", "tanh", "coth", "sh", "ch",
    "th", "tg", "ctg", "cotg", "log", "ln", "lg", "exp", "ker", "dim", "hom", "deg", "arg", "lim", "max", "min", "sup", "inf", "det", "gcd",
    "Pr", "tr", "Tr", "rank", "sgn", "sign", "diag", "span", "Var", "Cov", "erf" -> name
    "liminf" -> "lim\u2009inf"
    "limsup" -> "lim\u2009sup"
    "injlim" -> "inj\u2009lim"
    "projlim" -> "proj\u2009lim"
    else -> null
}

/** Delimiters by name, for `\left` and `\big`. */
private fun delimNamed(name: String): Int? = when (name) {
    "{", "lbrace" -> '{'.code
    "}", "rbrace" -> '}'.code
    "|", "Vert", "lVert", "rVert" -> 0x2016
    "vert", "lvert", "rvert", "mid" -> '|'.code
    "langle", "lang" -> 0x27E8
    "rangle", "rang" -> 0x27E9
    "lfloor" -> 0x230A
    "rfloor" -> 0x230B
    "lceil" -> 0x2308
    "rceil" -> 0x2309
    "lbrack" -> '['.code
    "rbrack" -> ']'.code
    "backslash" -> '\\'.code
    "uparrow" -> 0x2191
    "downarrow" -> 0x2193
    "updownarrow" -> 0x2195
    "Uparrow" -> 0x21D1
    "Downarrow" -> 0x21D3
    "lgroup" -> '('.code
    "rgroup" -> ')'.code
    "." -> MathParse.NO_DELIM
    else -> null
}

private fun sym(ch: Int, face: MathFace, cls: MathClass, italic: Boolean, font: MathFont): MathNode {
    val bold = font == MathFont.Bold || font == MathFont.BoldSymbol
    if (italic) return MathNode.Sym(ch, if (bold) MathFace.MathBoldItalic else MathFace.MathItalic, cls)
    return MathNode.Sym(ch, if (bold && face == MathFace.Main) MathFace.MainBold else face, cls)
}

/** A letter or digit in the current font. */
private fun letter(c: Int, font: MathFont): MathNode {
    val digit = isDigit(c)
    val upper = c in 'A'.code..'Z'.code
    val face = when (font) {
        MathFont.Normal -> if (digit) MathFace.Main else MathFace.MathItalic
        MathFont.Roman -> MathFace.Main
        MathFont.Bold -> MathFace.MainBold
        MathFont.Italic -> if (digit) MathFace.Main else MathFace.MainItalic
        MathFont.Blackboard -> if (upper || c == 'k'.code) MathFace.Ams else MathFace.Main
        MathFont.Calligraphic -> if (upper) MathFace.Caligraphic else MathFace.Main
        MathFont.Script -> if (upper) MathFace.Script else MathFace.Main
        MathFont.Fraktur -> MathFace.Fraktur
        MathFont.Sans -> MathFace.SansSerif
        MathFont.Mono -> MathFace.Typewriter
        MathFont.BoldSymbol -> if (digit) MathFace.MainBold else MathFace.MathBoldItalic
    }
    return MathNode.Sym(c, face, MathClass.Ord)
}
