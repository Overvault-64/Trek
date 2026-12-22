package dev.trek.mobile.proto

import java.util.Locale
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

// What goes with a message besides its words, as Trek on iPhone sends it. Photos go in the message
// itself (`send.images`, JPEGs in base64). Videos and files (feature `uploads`) go up first, a
// piece at a time (`upload_part`, answered with `upload_progress`), and the message names them by
// upload id (`send.files`). The computer keeps each and mentions it after the message's words, as
// its own composer mentions a file; the bubble shows those as chips ([MessageFiles]).

/** A photo sent with a message: `image/jpeg`, base64. */
data class ImageUpload(val mime: String, val data: String) {
    fun json(): JsonObject = buildJsonObject {
        put("mime", mime)
        put("data", data)
    }
}

object Uploads {
    /** The most one `upload_part` carries, before base64 (`trek_remote::MAX_UPLOAD_PART`). */
    const val PIECE: Int = 4 shl 20

    /** The biggest file the computer takes (`trek_remote::MAX_UPLOAD`). */
    const val MAX: Long = 2L shl 30

    /** At most this many photos and videos picked in one go. */
    const val PICK_LIMIT = 4
    /** The name a file sent from here is kept under on the computer, before its date (an iPhone's says `iPhone`). */
    const val FROM = "Android"

    /** A photo's longest side as it's sent, and about the most it weighs. */
    const val PHOTO_SIDE = 1600
    const val PHOTO_BYTES = 900_000

    /**
     * Where each piece of a file starts and how long it is: one piece of `size` after another, the
     * last one short, and a single empty piece for an empty file (the computer needs one to have it).
     */
    fun pieces(total: Long, size: Int = PIECE): List<Pair<Long, Int>> {
        if (total <= 0) return listOf(0L to 0)
        val step = size.coerceAtLeast(1).toLong()
        return generateSequence(0L) { it + step }.takeWhile { it < total }.map { it to minOf(step, total - it).toInt() }.toList()
    }

    /** Why a file is refused before anything goes: too big for the computer. */
    fun tooBig(name: String, size: Long): String? =
        if (size > MAX) "$name is ${fileSizeWords(size)}: the most the computer takes is ${fileSizeWords(MAX)}" else null

    /** What goes with attachments sent with no words: the agent and the transcript read it. */
    fun caption(photos: Int, videos: Int, files: Int): String {
        val total = photos + videos + files
        return when {
            videos == 0 && files == 0 -> if (total > 1) "Here are $total photos." else "Here's a photo."
            photos == 0 && files == 0 -> if (total > 1) "Here are $total videos." else "Here's a video."
            photos == 0 && videos == 0 -> if (total > 1) "Here are $total files." else "Here's a file."
            else -> "Here are $total attachments."
        }
    }

    /** "0:42", "1:02:05": a video's length on its tile. */
    fun clock(secs: Double): String {
        val s = Math.round(maxOf(0.0, secs)).toInt()
        return if (s >= 3600) String.format(Locale.ROOT, "%d:%02d:%02d", s / 3600, s / 60 % 60, s % 60)
        else String.format(Locale.ROOT, "%d:%02d", s / 60, s % 60)
    }
}

/**
 * "820 KB", "12.4 MB", "2.15 GB": a file's size, as the iPhone's file sizes read (decimal units,
 * more places as the unit grows, none that are zero).
 */
fun fileSizeWords(bytes: Long): String {
    if (bytes < 1000) return if (bytes == 1L) "1 byte" else "$bytes bytes"
    val units = listOf("KB" to 0, "MB" to 1, "GB" to 2, "TB" to 2)
    var value = bytes / 1000.0
    var i = 0
    while (i < units.lastIndex && Math.round(value * 100) / 100.0 >= 1000) {
        value /= 1000
        i++
    }
    val (unit, places) = units[i]
    val shown = String.format(Locale.ROOT, "%.${places}f", value).let { if (places > 0) it.trimEnd('0').trimEnd('.') else it }
    return "$shown $unit"
}

/**
 * The files a message mentions at its end, as the computer and its composer add them: `@/path` or,
 * with whitespace in it, `@"/path"`. Only absolute (or `~/`) paths at the very end count, after the
 * words; a mention in the middle of a sentence stays part of it.
 */
object MessageFiles {
    /** `text` without its trailing file mentions, and the paths they name, in order. */
    fun split(text: String): Pair<String, List<String>> {
        if ('@' !in text) return text to emptyList()
        data class Mention(val start: Int, val end: Int, val path: String)
        val mentions = mutableListOf<Mention>()
        var i = 0
        while (true) {
            val at = text.indexOf('@', i)
            if (at < 0) break
            val wordStart = at == 0 || text[at - 1].isWhitespace()
            val rest = at + 1
            val end: Int
            val path: String
            if (wordStart && rest < text.length && text[rest] == '"') {
                val close = text.indexOf('"', rest + 1)
                if (close < 0) break
                path = text.substring(rest + 1, close)
                end = close + 1
            } else {
                end = (rest until text.length).firstOrNull { text[it].isWhitespace() } ?: text.length
                path = text.substring(rest, end)
            }
            if (wordStart && (path.startsWith("/") || path.startsWith("~/"))) mentions.add(Mention(at, end, path))
            i = if (end > at) end else at + 1
            if (i >= text.length) break
        }
        // The run of them at the end: nothing but whitespace after each.
        var cut = text.length
        val files = mutableListOf<String>()
        for (m in mentions.asReversed()) {
            if (!text.substring(m.end, cut).all { it.isWhitespace() }) break
            files.add(0, m.path)
            cut = m.start
        }
        if (files.isEmpty()) return text to emptyList()
        return text.substring(0, cut).trim() to files
    }

    /**
     * The name to show for a file the computer keeps: its own name, without the `iPhone <date> at
     * <time> ` it was kept under.
     */
    fun displayName(path: String): String {
        val name = path.trimEnd('/').substringAfterLast('/')
        for (from in listOf("iPhone", Uploads.FROM)) {
            // `0` stands for a digit.
            val prefix = "$from 0000-00-00 at 00.00.00 "
            if (name.length <= prefix.length) continue
            val matches = name.zip(prefix).all { (c, p) -> if (p == '0') c in '0'..'9' else c == p }
            if (matches) return name.substring(prefix.length)
        }
        return name
    }
}
