package dev.trek.mobile.demo

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RectF
import android.util.Base64
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.ImageUpload
import dev.trek.mobile.proto.ServerMessage
import dev.trek.mobile.proto.Uploads
import java.io.ByteArrayOutputStream
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/**
 * The demo computer taking videos and files sent with a message (`uploads`), and sending a
 * message's images back (`attachment`): each piece answered with how far its file got; the message
 * then mentions each file where a computer keeps them, so the bubble shows its chips. A photo the
 * user sent comes back as it went; the demo's own messages have drawn ones.
 */
class DemoUploads {
    /** Upload ids the demo computer has whole, and their names. */
    private val received = mutableMapOf<String, String>()
    private val got = mutableMapOf<String, Long>()
    /** The photos of messages sent here, by item id. */
    private val photos = mutableMapOf<String, List<String>>()

    fun take(m: ClientMessage.UploadPart): ServerMessage {
        val key = m.uploadId.lowercase()
        if (m.total > Uploads.MAX) throw RequestFailed("${m.name} is too big to send", "bad_request")
        val before = if (m.offset == 0L) 0L else got[key] ?: throw RequestFailed("That upload isn't here: send the file again", "bad_request")
        val bytes = m.data.length / 4 * 3L - m.data.takeLast(2).count { it == '=' }
        val now = minOf(m.total, before + bytes)
        got[key] = now
        val done = now >= m.total
        if (done) received[key] = m.name
        return ServerMessage.UploadProgress(null, key, now, m.total, done)
    }

    /** `text` with a mention of each file after it, as a computer adds them. */
    fun mentioning(text: String, files: List<String>): String {
        if (files.isEmpty()) return text
        val stamp = SimpleDateFormat("yyyy-MM-dd 'at' HH.mm.ss", Locale.ROOT).format(Date())
        val mentions = files.map { id ->
            val name = received[id.lowercase()] ?: throw RequestFailed("A file this names isn't here: send it again", "bad_request")
            "@\"/Users/demo/Library/Application Support/dev.trek.Trek/uploads/iPhone $stamp $name\""
        }
        return (listOf(text.trim()).filter { it.isNotEmpty() } + mentions).joinToString(" ")
    }

    /** Keeps the photos a message went with, for its bubble. */
    fun keep(itemId: String, images: List<ImageUpload>) {
        if (images.isNotEmpty()) photos[itemId] = images.map { it.data }
    }

    fun attachment(m: ClientMessage.Attachment): ServerMessage {
        val data = photos[m.itemId]?.getOrNull(m.index) ?: drawn(m.index)
        return ServerMessage.AttachmentImage(null, m.threadId, m.itemId, m.index, data, false)
    }

    /** A screenshot of an app's list, as the demo's messages show one: blue rows, or orange. */
    private fun drawn(index: Int): String {
        val w = 360
        val h = 360
        val b = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(b)
        val (ink, wash) = if (index % 2 == 0) 0xFF5B78D6.toInt() to 0xFFE6E9F8.toInt() else 0xFFC9785A.toInt() to 0xFFF6E3DC.toInt()
        canvas.drawColor(wash)
        val fill = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0xFFF8F8FC.toInt() }
        val stroke = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = ink; style = Paint.Style.STROKE; strokeWidth = 9f }
        for (row in 0 until 4) {
            val r = RectF(14f, 14f + row * 84f, w - 14f, 14f + row * 84f + 72f)
            canvas.drawRoundRect(r, 16f, 16f, fill)
            canvas.drawRoundRect(r, 16f, 16f, stroke)
        }
        val out = ByteArrayOutputStream()
        b.compress(Bitmap.CompressFormat.JPEG, 85, out)
        return Base64.encodeToString(out.toByteArray(), Base64.NO_WRAP)
    }
}
