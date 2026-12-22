package dev.trek.mobile.demo

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.util.Base64
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.MediaChunk
import dev.trek.mobile.proto.MediaRequest
import dev.trek.mobile.proto.ServerMessage
import dev.trek.mobile.proto.wireJson
import java.io.ByteArrayOutputStream
import kotlin.math.abs
import kotlin.math.min
import kotlin.math.roundToInt
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.encodeToJsonElement
import kotlinx.serialization.json.jsonObject

/** The demo computer's pictures for the paths its threads name: a screen's worth of a made-up app, drawn. */
internal object DemoMedia {
    fun answer(m: MediaRequest): ServerMessage.Reply {
        val maxPx = m.maxPx ?: throw RequestFailed("The demo has no videos to send.", "not_found")
        val (bytes, w, h) = picture(m.path, min(maxPx, 2048))
        val chunk = MediaChunk(
            thread_id = m.threadId, path = m.path, mime = "image/jpeg", offset = 0, total = bytes.size.toLong(),
            bytes_b64 = Base64.encodeToString(bytes, Base64.NO_WRAP), width = w, height = h,
        )
        return ServerMessage.Reply("media", null, JsonObject(wireJson.encodeToJsonElement(chunk).jsonObject + ("type" to JsonPrimitive("media"))))
    }

    /** As the iPhone's demo draws it: a wash of one hue, six bars and a white panel. */
    fun picture(path: String, maxPx: Int): Triple<ByteArray, Int, Int> {
        val frame = "frame" in path
        val (fw, fh) = if (frame) 1280f to 720f else 1600f to 1000f
        val scale = min(1f, maxPx / maxOf(fw, fh))
        val w = (fw * scale).roundToInt()
        val h = (fh * scale).roundToInt()
        val hue = abs(path.hashCode() % 360).toFloat()
        val bitmap = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(bitmap)
        val paint = Paint()
        canvas.drawColor(Color.HSVToColor(floatArrayOf(hue, 0.35f, 0.95f)))
        paint.color = Color.HSVToColor(floatArrayOf(hue, 0.55f, 0.7f))
        for (i in 0 until 6) {
            val y = h * (0.12f + i * 0.13f)
            canvas.drawRect(w * 0.08f, y, w * 0.08f + w * (0.84f - (i % 3) * 0.18f), y + h * 0.06f, paint)
        }
        paint.color = Color.argb(217, 255, 255, 255)
        canvas.drawRect(w * 0.62f, h * 0.55f, w * 0.92f, h * 0.91f, paint)
        val out = ByteArrayOutputStream()
        bitmap.compress(Bitmap.CompressFormat.JPEG, 80, out)
        bitmap.recycle()
        return Triple(out.toByteArray(), w, h)
    }
}
