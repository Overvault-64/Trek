package dev.trek.mobile.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableDoubleStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.animation.core.withInfiniteAnimationFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.clearAndSetSemantics
import dev.trek.mobile.ui.theme.Trek
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.ceil
import kotlin.math.roundToInt
import kotlin.math.sin

/** The words under a working turn, one every few seconds (Trek on iPhone's `TrailWord`). */
object TrailWord {
    val words = listOf(
        "Breaking trail", "Reading the map", "Route-finding", "Scouting ahead", "Checking the compass",
        "Marking the trail", "Following the cairns", "Gaining elevation", "Crossing the ridge",
        "Charting a course", "Stacking cairns", "Traversing", "Wayfinding", "Trailblazing",
    )

    /** How long each word stays before the next, in seconds. */
    const val EVERY = 6uL

    /**
     * The word for a turn that has run [secs] seconds. [seed] (the thread id) keeps threads from
     * moving in lockstep: each strides through the list from its own start by a stride coprime
     * with its length, so every word comes round once a lap and never twice in a row.
     */
    fun word(seed: String, secs: ULong): String {
        val n = words.size.toULong()
        var h = 0xcbf29ce484222325uL
        for (b in seed.encodeToByteArray()) h = (h xor (b.toUByte().toULong())) * 0x100000001b3uL
        fun gcd(a0: ULong, b0: ULong): ULong {
            var a = a0
            var b = b0
            while (b != 0uL) { val t = a % b; a = b; b = t }
            return a
        }
        var stride = 1uL
        for (k in 1uL until n) {
            val s = ((h shr 7) + k) % n
            if (s > 1uL && gcd(s, n) == 1uL) { stride = s; break }
        }
        val i = (h % n + (secs / EVERY) % n * stride) % n
        return words[i.toInt()]
    }

    /** "Breaking trail…" */
    fun line(seed: String, since: Long?, now: Long): String {
        val secs = since?.let { ((now - it) / 1000).coerceAtLeast(0) } ?: 0
        return word(seed, secs.toULong()) + "…"
    }
}

/**
 * The Mac's pixel hiker: hat, pack, a four-pose walk that bobs a pixel on each contact, and a
 * standing pose. Eight colours, each with a dark and a light value.
 */
object HikerSprite {
    const val WIDTH = 12
    const val HEIGHT = 16

    val poses: List<List<String>> = listOf(
        listOf("....hhhh....", "..hhhhhhhh..", "....ssss....", "....ssos....", ".EE..ss.....", "EEEEKKKK....",
            "EEEEKKKKK...", "EeEEKKKKs...", "EeEEKKKK....", ".EEEKKKK....", "....KKKK....", "....KKK.....",
            "....KKK.....", "....KKK.....", "....KKK.....", "....bbbb...."),
        listOf("............", "....hhhh....", "..hhhhhhhh..", "....ssss....", "....ssos....", ".EE..ss.....",
            "EEEEKKKK....", "EEEEKKKK....", "EeEEKKKK....", "EeEEsKKK....", ".EEEKKKK....", "....KKKK....",
            "...kkKKKK...", "..kk...KK...", ".kk.....KK..", ".b......bbb."),
        listOf("....hhhh....", "..hhhhhhhh..", "....ssss....", "....ssos....", ".EE..ss.....", "EEEEKKKK....",
            "EEEEKKKKK...", "EeEEKKKKs...", "EeEEKKKK....", ".EEEKKKK....", "....KKKK....", "....KKkk....",
            "....KK.kk...", "....KK..k...", "....KK..bb..", "....bbb....."),
        listOf("............", "....hhhh....", "..hhhhhhhh..", "....ssss....", "....ssos....", ".EE..ss.....",
            "EEEEKKKK....", "EEEEKKKKK...", "EeEEKKKKKs..", "EeEEKKKK....", ".EEEKKKK....", "....KKKK....",
            "...KKkkkk...", "..KK...kk...", ".KK.....kk..", ".b......bbb."),
        listOf("....hhhh....", "..hhhhhhhh..", "....ssss....", "....ssos....", ".EE..ss.....", "EEEEKKKK....",
            "EEEEKKKKK...", "EeEEKKKKs...", "EeEEKKKK....", ".EEEKKKK....", "....kkKK....", "....kkKK....",
            "....kk.KK...", "....kk..K...", "....kk..bb..", "....bbb....."),
    )

    /** `h` hat, `s` skin, `o` eye, `K` near side, `k` far leg, `b` boots, `E` the pack, `e` its shade. */
    fun color(c: Char, dark: Boolean): Color? {
        val (d, l) = when (c) {
            'h' -> 0xC9A47C to 0xB58A5C
            's' -> 0xEBC6A0 to 0xE9BF95
            'o' -> 0x1A1A1C to 0x1A1A1C
            'K' -> 0x9A9AA2 to 0x55555B
            'k' -> 0x5C5C63 to 0x9C9A95
            'b' -> 0x8A5A2E to 0x6B4423
            // The pack: neutral, as on the Mac. Work in progress wears no colour.
            'E' -> 0xD4D4D8 to 0x71717A
            'e' -> 0xA1A1AA to 0x52525B
            else -> return null
        }
        return Color(0xFF000000 or (if (dark) d else l).toLong())
    }

    private fun cells(dark: Boolean) = poses.map { pose ->
        pose.flatMapIndexed { y, row -> row.mapIndexedNotNull { x, ch -> color(ch, dark)?.let { Triple(x, y, it) } } }
    }
    val darkCells = cells(true)
    val lightCells = cells(false)

    /** Where the hiker is (0…1 along the trail), whether it's in stride, and which way it faces. */
    fun pose(clock: Double): Triple<Double, Boolean, Boolean> {
        val t = (clock % LAP) / LAP
        val (raw, right) = if (t < 0.5) t * 2 to true else 2 - t * 2 to false
        val pos = 0.5 - 0.5 * cos(PI * raw)
        val speed = sin(PI * raw)
        return Triple(pos, speed >= 0.15, right)
    }

    /** One lap there and back, in seconds; frames a second; art pixels covered per pose. */
    const val LAP = 16.0
    const val FPS = 16.0
    const val STEP = 4.0
}

/**
 * A dotted trail the width of its parent with the hiker walking it, there and back over 16
 * seconds, slowing to turn at each end, as on the Mac and the iPhone. Still (animations off), it
 * stands near the start facing ahead. Its clock is the thread's own, kept while the screen is up.
 */
@Composable
fun TrailView(id: String, modifier: Modifier = Modifier) {
    val c = Trek.colors
    val still = reduceMotion()
    val density = LocalDensity.current.density
    // A sprite pixel snapped to whole device pixels (1.5 dp).
    val cell = ceil(1.5f * density)
    val heightDp = (HikerSprite.HEIGHT * cell + 4 * density) / density
    var walked by remember(id) { mutableDoubleStateOf(0.0) }
    if (!still) LaunchedEffect(id) {
        // Steps of at most a few frames at once, published 16 times a second.
        var last = -1L
        var clock = walked
        while (true) {
            withInfiniteAnimationFrameNanos { now ->
                if (last >= 0) clock += ((now - last) / 1e9).coerceIn(0.0, 0.2)
                last = now
                if (clock - walked >= 1 / HikerSprite.FPS) walked = clock
            }
        }
    }
    val dots = c.text.copy(alpha = 0.16f)
    val cells = if (c.dark) HikerSprite.darkCells else HikerSprite.lightCells
    Canvas(modifier.fillMaxWidth().height(androidx.compose.ui.unit.Dp(heightDp)).clearAndSetSemantics {}) {
        val ground = (size.height - 2 * density).roundToInt().toFloat()
        var x = 2 * density
        while (x < size.width - 2 * density) {
            drawRoundRect(dots, Offset(x, ground - density), Size(2 * density, 2 * density), CornerRadius(density))
            x += 7 * density
        }
        val (pos, walking, right) = if (still) Triple(0.06, false, true) else HikerSprite.pose(walked)
        val spriteW = HikerSprite.WIDTH * cell
        val travel = (size.width - spriteW - 8 * density).coerceAtLeast(0f)
        val left = ((4 * density + travel * pos.toFloat()) / cell).roundToInt() * cell
        // A pose every few art pixels covered, so the feet stay planted; standing while it turns.
        val frame = if (!walking) 0 else 1 + (((travel * pos / cell) / HikerSprite.STEP).toInt() % 4)
        val top = ground - density - HikerSprite.HEIGHT * cell
        for ((cx, cy, color) in cells[frame]) {
            val col = if (right) cx else HikerSprite.WIDTH - 1 - cx
            drawRect(color, Offset(left + col * cell, top + cy * cell), Size(cell, cell))
        }
    }
}
