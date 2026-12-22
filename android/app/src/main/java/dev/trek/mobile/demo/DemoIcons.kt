package dev.trek.mobile.demo

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Path
import android.graphics.Shader
import android.util.Base64
import java.io.ByteArrayOutputStream
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

/**
 * The icons chosen for two of the demo's projects, as a computer sends them: a 96 px PNG, a shape
 * to tint (a compass, as the iPhone's demo has) or a picture (a dusk over hills).
 */
internal object DemoIcons {
    const val COMPASS = "demo-compass"
    const val PHOTO = "demo-photo"

    /** The icon of project [id], as the reply to `icon`. */
    fun of(id: String): JsonObject? {
        val hash = when (id) { "p-atlas" -> COMPASS; "p-field" -> PHOTO; else -> return null }
        val bitmap = Bitmap.createBitmap(96, 96, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(bitmap)
        if (hash == COMPASS) compass(canvas) else dusk(canvas)
        val png = ByteArrayOutputStream().also { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }.toByteArray()
        return buildJsonObject {
            put("project_id", id)
            put("hash", hash)
            put("png", Base64.encodeToString(png, Base64.NO_WRAP))
            put("template", hash == COMPASS)
        }
    }

    private fun compass(canvas: Canvas) {
        val ink = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.BLACK; style = Paint.Style.STROKE; strokeWidth = 8.5f; strokeJoin = Paint.Join.ROUND }
        canvas.drawCircle(48f, 48f, 42f, ink)
        ink.style = Paint.Style.FILL_AND_STROKE
        ink.strokeWidth = 3f
        // The needle, north-east to south-west, around its pin.
        canvas.drawPath(Path().apply {
            moveTo(69f, 27f); lineTo(54.5f, 54.5f); lineTo(27f, 69f); lineTo(41.5f, 41.5f); close()
            addCircle(48f, 48f, 6.5f, Path.Direction.CW)
            fillType = Path.FillType.EVEN_ODD
        }, ink)
    }

    private fun dusk(canvas: Canvas) {
        val paint = Paint(Paint.ANTI_ALIAS_FLAG)
        paint.shader = LinearGradient(0f, 0f, 0f, 96f, Color.rgb(0x58, 0x56, 0xD6), Color.rgb(0xFF, 0x95, 0x00), Shader.TileMode.CLAMP)
        canvas.drawRect(0f, 0f, 96f, 96f, paint)
        paint.shader = null
        paint.color = Color.rgb(31, 31, 31)
        canvas.drawPath(Path().apply {
            moveTo(0f, 96f); lineTo(0f, 66f)
            quadTo(24f, 44f, 52f, 60f); quadTo(76f, 40f, 96f, 58f)
            lineTo(96f, 96f); close()
        }, paint)
    }
}
