package dev.trek.mobile.demo

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.RectF
import android.graphics.Typeface
import java.io.ByteArrayOutputStream
import java.util.UUID
import kotlin.math.min
import kotlin.math.roundToInt

/** The demo computer's pictures in notes: a whiteboard sketch drawn on the fly, and the photos the phone adds, kept in memory. */
internal class DemoNoteImages {
    private val added = mutableMapOf<String, ByteArray>()

    /** Keeps a photo the phone sent; its link from a note. */
    fun add(data: ByteArray): String = "attachments/${UUID.randomUUID().toString().take(12)}.jpg".also { added[it] = data }

    /** The picture at [path], as a JPEG fitting [maxPx] a side, with its size. */
    fun picture(path: String, maxPx: Int): Triple<ByteArray, Int, Int>? {
        val image = added[path]?.let { BitmapFactory.decodeByteArray(it, 0, it.size) } ?: if (path == WHITEBOARD) sketch() else return null
        val scale = min(1f, maxPx.toFloat() / maxOf(image.width, image.height, 1))
        val w = (image.width * scale).roundToInt().coerceAtLeast(1)
        val h = (image.height * scale).roundToInt().coerceAtLeast(1)
        val out = ByteArrayOutputStream()
        Bitmap.createScaledBitmap(image, w, h, true).compress(Bitmap.CompressFormat.JPEG, 82, out)
        return Triple(out.toByteArray(), w, h)
    }

    /** Boxes and arrows in marker on a whiteboard: phone, queue, computer. */
    private fun sketch(): Bitmap {
        val bitmap = Bitmap.createBitmap(1600, 1000, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(bitmap)
        canvas.drawColor(Color.rgb(245, 245, 245))
        val inks = listOf(Color.rgb(33, 89, 191), Color.rgb(204, 56, 51), Color.rgb(26, 128, 77))
        val boxes = listOf(120f, 630f, 1140f).map { RectF(it, 360f, it + 340f, 580f) }
        val line = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE; strokeWidth = 10f; strokeCap = Paint.Cap.ROUND; strokeJoin = Paint.Join.ROUND }
        val words = Paint(Paint.ANTI_ALIAS_FLAG).apply { textSize = 72f; typeface = Typeface.create(Typeface.DEFAULT, 800, false); textAlign = Paint.Align.CENTER }
        for ((i, box) in boxes.withIndex()) {
            line.color = inks[i]
            canvas.drawRoundRect(box, 28f, 28f, line)
            words.color = inks[i]
            canvas.drawText(listOf("Phone", "Queue", "Mac")[i], box.centerX(), box.centerY() - (words.ascent() + words.descent()) / 2, words)
        }
        line.color = Color.rgb(51, 51, 51)
        line.strokeWidth = 9f
        for ((a, b) in boxes.zipWithNext()) {
            val y = a.centerY()
            canvas.drawLine(a.right + 20, y, b.left - 20, y, line)
            canvas.drawLine(b.left - 60, y - 36, b.left - 20, y, line)
            canvas.drawLine(b.left - 60, y + 36, b.left - 20, y, line)
        }
        fun left(text: String, x: Float, top: Float, size: Float, color: Int, face: Typeface) {
            words.apply { textAlign = Paint.Align.LEFT; textSize = size; this.color = color; typeface = face }
            canvas.drawText(text, x, top - words.ascent(), words)
        }
        left("retry with backoff", 560f, 680f, 56f, inks[1], Typeface.create(Typeface.DEFAULT, Typeface.ITALIC))
        left("Sync flow", 120f, 120f, 96f, Color.rgb(38, 38, 38), Typeface.create(Typeface.DEFAULT, 900, false))
        return bitmap
    }

    companion object {
        const val WHITEBOARD = "attachments/3f2a9c41d07e.png"
    }
}
