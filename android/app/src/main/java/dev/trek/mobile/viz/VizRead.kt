package dev.trek.mobile.viz

import com.dokar.quickjs.QuickJs
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.runBlocking
import java.util.concurrent.Callable
import java.util.concurrent.Executors

/** What a finished block draws. */
data class VizDrawn(
    val viz: Visualization,
    /** What was left out or drawn another way: one quiet line under the picture. */
    val notes: List<String> = emptyList(),
    /** Text cut to fit, with the whole of it. */
    val whole: Map<String, String> = emptyMap(),
    /** The block as it was written. */
    val source: String,
)

/**
 * Reads a finished `trek-viz` block as a picture. There is always one: what the strict reader
 * refuses (`VizParse.parse`) is repaired, drawn in part, drawn as another type, listed or, at the
 * last, shown as its own text.
 *
 * That forgiving half is the web remote's, `viz-read.js`, run here as it is rather than written
 * again in Kotlin: the same block then draws the same picture on both phones, in the browser and
 * (by `fixtures/viz-broken.json`) on the Mac. It is a pure function from text to JSON; the engine
 * it runs in has no page, no network and no way back into the app. `resources/viz-read.js` is the
 * web's own file, kept the same by script/site/test/viz.test.mjs.
 */
object VizRead {
    fun read(payload: String): VizDrawn {
        try {
            return VizDrawn(VizParse.parse(payload), source = payload)
        } catch (_: VizError) {
            // The forgiving reader has it.
        }
        return Salvager.salvage(payload) ?: plain(payload)
    }

    /** A tutor's question block as words to read: the question and its options, never its answer. */
    fun questionWords(data: String): String = Salvager.questionWords(data) ?: "*A question was here, but it couldn’t be read.*"

    /** The block's own text, for when nothing else could be made of it. */
    fun plain(payload: String): VizDrawn {
        val trimmed = payload.trim()
        val text = if (trimmed.codePointCount(0, trimmed.length) > 4000) {
            trimmed.substring(0, trimmed.offsetByCodePoints(0, 4000))
        } else {
            trimmed
        }
        return VizDrawn(
            Visualization("", "", VizContent.Plain(text), JsonValue.Str(payload)),
            notes = if (text.isEmpty()) listOf("This block is empty") else emptyList(),
            source = payload,
        )
    }
}

/**
 * The script, loaded the first time a block needs it. The engine checks its stack against the
 * thread that made it, so one thread of its own makes it and runs it, one block at a time.
 *
 * Text crosses the engine's native bridge as ASCII with `\u` escapes, both ways: the bridge
 * speaks Java's "modified UTF-8", which mangles emoji and every other character outside the
 * basic plane. A block goes in as a string literal in the code that reads it: the script never
 * calls back into the app.
 */
private object Salvager {
    /** As far as the script reads a block; one more says it was cut. */
    private const val MAX_CHARS = 256 * 1024 + 1

    private val thread = Executors.newSingleThreadExecutor { run ->
        Thread(null, run, "viz-read", 4L * 1024 * 1024).apply { isDaemon = true }
    }
    private val dispatcher = thread.asCoroutineDispatcher()

    private var engine: QuickJs? = null

    /** The script's answers as ASCII JSON, with no half of a surrogate pair left on its own. */
    private const val SAY = """
        const trekWhole = (s) => s.replace(/[\ud800-\udbff][\udc00-\udfff]|[\ud800-\udfff]/g, (m) => m.length === 2 ? m : '\ufffd');
        const trekSay = (v) => JSON.stringify(v, (k, x) => typeof x === 'string' ? trekWhole(x) : x)
          .replace(/[^\x00-\x7e]/g, (c) => '\\u' + c.charCodeAt(0).toString(16).padStart(4, '0'));
        null
    """

    private fun load(): QuickJs {
        engine?.let { return it }
        val module = checkNotNull(Salvager::class.java.getResourceAsStream("/viz-read.js")) { "viz-read.js is not in the app" }
            .use { it.readBytes().toString(Charsets.UTF_8) }
        val js = QuickJs.create(dispatcher)
        js.memoryLimit = 96L * 1024 * 1024
        js.maxStackSize = 1024L * 1024
        runBlocking {
            // A module's exports are a script's globals; it imports nothing.
            js.evaluate<Any?>(("\n$module").replace("\nexport ", "\n") + "\nnull")
            js.evaluate<Any?>(SAY)
        }
        engine = js
        return js
    }

    /** The answer of `code` about `payload`, or null. The engine is made again after any failure. */
    private fun run(payload: String, code: (literal: String) -> String): JsonValue? = thread.submit(
        Callable {
            val answer = try {
                val read = if (payload.length > MAX_CHARS) payload.substring(0, MAX_CHARS) else payload
                (runBlocking { load().evaluate<Any?>(code(ascii(read))) } as? String)?.let(JsonReader::parse)
            } catch (e: Exception) {
                null
            }
            // Out of memory or a fault in the script: this block shows as its text.
            if (answer == null) {
                runCatching { engine?.close() }
                engine = null
            }
            answer
        },
    ).get()

    /** `s` as a JavaScript string literal of printable ASCII: nothing in it can end the literal. */
    private fun ascii(s: String): String {
        val out = StringBuilder(s.length + 16).append('"')
        for (c in s) {
            if (c == '"' || c == '\\') {
                out.append('\\').append(c)
            } else if (c.code in 0x20..0x7E) {
                out.append(c)
            } else {
                out.append("\\u")
                for (shift in 12 downTo 0 step 4) out.append("0123456789abcdef"[(c.code shr shift) and 0xF])
            }
        }
        return out.append('"').toString()
    }

    fun questionWords(data: String): String? =
        (run(data) { "trekSay(String(questionWords($it)))" } as? JsonValue.Str)?.value

    fun salvage(payload: String): VizDrawn? {
        val root = run(payload) {
            "(() => { const { viz, notes, whole } = salvage($it); return trekSay({ viz, notes, whole }); })()"
        } as? JsonValue.Obj ?: return null
        fun member(key: String) = root.members.firstOrNull { it.key == key }?.value
        fun strings(value: JsonValue?) = (value as? JsonValue.Arr)?.items?.mapNotNull { (it.value as? JsonValue.Str)?.value } ?: emptyList()
        val json = member("viz") ?: return null
        val viz = runCatching { VizParse.salvaged(json) }.getOrNull() ?: return null
        val whole = LinkedHashMap<String, String>()
        (member("whole") as? JsonValue.Arr)?.items?.forEach { pair ->
            val both = strings(pair.value)
            if (both.size == 2 && both[0] !in whole) whole[both[0]] = both[1]
        }
        return VizDrawn(viz, strings(member("notes")), whole, payload)
    }
}

/** A `trek-viz` fence as the transcript draws it. */
sealed interface VizBlock {
    /** Finished: whatever was written, it draws. */
    data class Drawn(val drawn: VizDrawn) : VizBlock

    /** Its fence hasn't closed: what's been written so far. */
    data class Arriving(val partial: VizParse.Partial, val source: String) : VizBlock

    companion object {
        private val cache = HashMap<String, VizBlock>()

        /**
         * The block for [payload], the JSON between the fences; [closed]: its closing fence is
         * written. Parsed once per payload, so an answer streaming below a finished chart doesn't
         * reparse it.
         */
        fun make(payload: String, closed: Boolean): VizBlock {
            val key = (if (closed) "c" else "o") + payload
            synchronized(cache) { cache[key] }?.let { return it }
            // One still being written changes with every word: not worth keeping.
            if (!closed) return Arriving(VizParse.partial(payload), payload)
            val block = Drawn(VizRead.read(payload))
            synchronized(cache) {
                if (cache.size > 512) cache.clear()
                cache[key] = block
            }
            return block
        }
    }
}
