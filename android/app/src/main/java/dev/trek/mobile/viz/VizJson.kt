package dev.trek.mobile.viz

/** A JSON value with its members in the order written (for unknown-field checks and for copying). */
sealed interface JsonValue {
    data object Null : JsonValue
    data class Bool(val value: Boolean) : JsonValue

    /** [integer]: written without a fraction or exponent. [text]: as written. */
    data class Num(val value: Double, val integer: Boolean, val text: String) : JsonValue
    data class Str(val value: String) : JsonValue
    data class Arr(val items: List<JsonItem>) : JsonValue
    data class Obj(val members: List<JsonMember>) : JsonValue

    /** How serde names it in "invalid type: …". */
    val unexpected: String
        get() = when (this) {
            Null -> "null"
            is Bool -> "boolean `$value`"
            is Num -> if (integer) "integer `$text`" else "floating point `$text`"
            is Str -> "string ${quote(value)}"
            is Arr -> "sequence"
            is Obj -> "map"
        }

    /** Indented two spaces, members in the order written: what "Copy data as JSON" copies. */
    fun pretty(indent: String = ""): String {
        val inner = "$indent  "
        return when (this) {
            Null -> "null"
            is Bool -> value.toString()
            is Num -> text
            is Str -> quote(value)
            is Arr -> if (items.isEmpty()) "[]" else
                "[\n" + items.joinToString(",\n") { inner + it.value.pretty(inner) } + "\n$indent]"
            is Obj -> if (members.isEmpty()) "{}" else
                "{\n" + members.joinToString(",\n") { inner + quote(it.key) + ": " + it.value.pretty(inner) } + "\n$indent}"
        }
    }

    companion object {
        fun quote(s: String): String {
            val out = StringBuilder("\"")
            for (c in s) {
                when (c) {
                    '"' -> out.append("\\\"")
                    '\\' -> out.append("\\\\")
                    '\n' -> out.append("\\n")
                    '\r' -> out.append("\\r")
                    '\t' -> out.append("\\t")
                    '\b' -> out.append("\\b")
                    '\u000C' -> out.append("\\f")
                    else -> if (c.code < 0x20) out.append("\\u%04x".format(c.code)) else out.append(c)
                }
            }
            return out.append('"').toString()
        }
    }
}

/** A value in an array or object, with where it ends in the text (for errors that say where). */
data class JsonItem(val value: JsonValue, val end: Int)

/** [keyEnd]: just past the key's closing quote. */
data class JsonMember(val key: String, val keyEnd: Int, val value: JsonValue, val end: Int)

sealed class VizError(message: String) : Exception(message) {
    class TooLarge(val bytes: Int) : VizError("visualization is $bytes bytes")
    class Json(val detail: String) : VizError(detail)
    class Version(val version: Int) : VizError("unsupported version $version")
    class Invalid(val detail: String) : VizError(detail)
}

/**
 * A strict JSON reader whose errors read like serde_json's ("expected `,` or `}` at line 1
 * column 40"), so a refused block says the same thing on every screen. Offsets are of UTF-8 bytes.
 */
class JsonReader(text: String) {
    val bytes: ByteArray = text.toByteArray(Charsets.UTF_8)
    private var i = 0
    private var depth = 0

    /** The value and where it ends. */
    fun document(): JsonItem {
        skip()
        val v = value()
        val end = i
        skip()
        if (i < bytes.size) throw fail("trailing characters")
        return JsonItem(v, end)
    }

    private fun fail(message: String, eof: Boolean = false): VizError =
        VizError.Json("$message at ${place(bytes, if (eof) i else i + 1)}")

    private fun at(k: Int): Char = (bytes[k].toInt() and 0xFF).toChar()

    private fun skip() {
        while (i < bytes.size && at(i).let { it == ' ' || it == '\n' || it == '\r' || it == '\t' }) i++
    }

    private fun value(): JsonValue {
        if (i >= bytes.size) throw fail("EOF while parsing a value", eof = true)
        return when (at(i)) {
            '{' -> obj()
            '[' -> array()
            '"' -> JsonValue.Str(string())
            't' -> { word("true"); JsonValue.Bool(true) }
            'f' -> { word("false"); JsonValue.Bool(false) }
            'n' -> { word("null"); JsonValue.Null }
            '-', in '0'..'9' -> number()
            else -> throw fail("expected value")
        }
    }

    private fun word(w: String) {
        for (c in w) {
            if (i >= bytes.size) throw fail("EOF while parsing a value", eof = true)
            if (at(i) != c) throw fail("expected ident")
            i++
        }
    }

    private fun nest() {
        depth++
        if (depth > 128) throw fail("recursion limit exceeded")
    }

    private fun obj(): JsonValue {
        nest()
        try {
            i++
            val members = mutableListOf<JsonMember>()
            skip()
            if (i < bytes.size && at(i) == '}') { i++; return JsonValue.Obj(members) }
            while (true) {
                skip()
                if (i >= bytes.size) throw fail("EOF while parsing an object", eof = true)
                if (at(i) != '"') throw fail(if (at(i) == '}') "trailing comma" else "key must be a string")
                val key = string()
                val keyEnd = i
                skip()
                if (i >= bytes.size) throw fail("EOF while parsing an object", eof = true)
                if (at(i) != ':') throw fail("expected `:`")
                i++
                skip()
                val v = value()
                members.add(JsonMember(key, keyEnd, v, i))
                skip()
                if (i >= bytes.size) throw fail("EOF while parsing an object", eof = true)
                if (at(i) == ',') { i++; continue }
                if (at(i) == '}') { i++; return JsonValue.Obj(members) }
                throw fail("expected `,` or `}`")
            }
        } finally {
            depth--
        }
    }

    private fun array(): JsonValue {
        nest()
        try {
            i++
            val items = mutableListOf<JsonItem>()
            skip()
            if (i < bytes.size && at(i) == ']') { i++; return JsonValue.Arr(items) }
            while (true) {
                skip()
                if (i < bytes.size && at(i) == ']' && items.isNotEmpty()) throw fail("trailing comma")
                val v = value()
                items.add(JsonItem(v, i))
                skip()
                if (i >= bytes.size) throw fail("EOF while parsing a list", eof = true)
                if (at(i) == ',') { i++; continue }
                if (at(i) == ']') { i++; return JsonValue.Arr(items) }
                throw fail("expected `,` or `]`")
            }
        } finally {
            depth--
        }
    }

    private fun string(): String {
        i++
        val out = java.io.ByteArrayOutputStream()
        while (true) {
            if (i >= bytes.size) throw fail("EOF while parsing a string", eof = true)
            val c = bytes[i].toInt() and 0xFF
            if (c == '"'.code) { i++; return String(out.toByteArray(), Charsets.UTF_8) }
            if (c < 0x20) throw fail("control character (\\u0000-\\u001F) found while parsing a string")
            if (c != '\\'.code) { out.write(c); i++; continue }
            i++
            if (i >= bytes.size) throw fail("EOF while parsing a string", eof = true)
            val e = at(i)
            i++
            when (e) {
                '"' -> out.write(0x22)
                '\\' -> out.write(0x5C)
                '/' -> out.write(0x2F)
                'b' -> out.write(0x08)
                'f' -> out.write(0x0C)
                'n' -> out.write(0x0A)
                'r' -> out.write(0x0D)
                't' -> out.write(0x09)
                'u' -> {
                    var scalar = hex4()
                    if (scalar in 0xD800 until 0xDC00) {
                        if (!(i + 1 < bytes.size && at(i) == '\\' && at(i + 1) == 'u')) throw fail("unexpected end of hex escape")
                        i += 2
                        val low = hex4()
                        if (low !in 0xDC00 until 0xE000) throw fail("lone leading surrogate in hex escape")
                        scalar = 0x10000 + ((scalar - 0xD800) shl 10) + (low - 0xDC00)
                    }
                    if (scalar in 0xD800 until 0xE000 || scalar > 0x10FFFF) throw fail("invalid unicode code point")
                    out.write(String(Character.toChars(scalar)).toByteArray(Charsets.UTF_8))
                }
                else -> throw fail("invalid escape")
            }
        }
    }

    private fun hex4(): Int {
        var v = 0
        repeat(4) {
            if (i >= bytes.size) throw fail("EOF while parsing a string", eof = true)
            val d = Character.digit(at(i), 16)
            if (d < 0 || at(i).code > 0x7F) throw fail("invalid escape")
            v = v * 16 + d
            i++
        }
        return v
    }

    private fun digits(): Int {
        val s = i
        while (i < bytes.size && at(i) in '0'..'9') i++
        return i - s
    }

    private fun number(): JsonValue {
        val start = i
        var integer = true
        if (at(i) == '-') i++
        if (i >= bytes.size) throw fail("EOF while parsing a value", eof = true)
        if (at(i) == '0') i++ else if (digits() == 0) throw fail("invalid number")
        if (i < bytes.size && at(i) == '.') {
            integer = false
            i++
            if (digits() == 0) throw fail(if (i < bytes.size) "invalid number" else "EOF while parsing a value", eof = i >= bytes.size)
        }
        if (i < bytes.size && (at(i) == 'e' || at(i) == 'E')) {
            integer = false
            i++
            if (i < bytes.size && (at(i) == '+' || at(i) == '-')) i++
            if (digits() == 0) throw fail(if (i < bytes.size) "invalid number" else "EOF while parsing a value", eof = i >= bytes.size)
        }
        val text = String(bytes, start, i - start, Charsets.UTF_8)
        val v = text.toDoubleOrNull() ?: throw fail("invalid number")
        return JsonValue.Num(v, integer, text)
    }

    companion object {
        fun parse(text: String): JsonValue = JsonReader(text).document().value

        /** "line 1 column 40" for the byte just before [offset], as serde_json counts. */
        fun place(bytes: ByteArray, offset: Int): String {
            var line = 1
            var start = 0
            for (k in 0 until minOf(offset, bytes.size)) if (bytes[k] == '\n'.code.toByte()) {
                line++
                start = k + 1
            }
            return "line $line column ${offset - start}"
        }
    }
}
