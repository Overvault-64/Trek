package dev.trek.mobile.model

import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow

/*
 * The background art, as the iPhone has it (ios/Trek/Design/Backgrounds.swift): the computer's four
 * collections cut to a phone's shape, and a scrim of the theme's ground over them, just strong
 * enough that text keeps 4.5:1 and grey text 3:1, with the user's Dim on top.
 */

/** A labelled group of pieces. [placement] is where a piece goes when picked; null keeps the user's choice. */
enum class ArtCollection(val key: String, val title: String, val note: String, val placement: ArtPlacement?,
                         private val night: Int, private val paper: Int) {
    CLASSIC("classic", "Classic", "Dithered ridges, wherever you put them.", null, 0xFFFFFF, 0x000000),
    PAINTINGS("paintings", "Paintings", "Public-domain landscapes in Trek's colours, behind your threads and the chat.",
        ArtPlacement.CHAT, 0xFF7A3D, 0x6A6058),
    ASCII("ascii", "ASCII", "Mountains drawn in text. Behind the thread list only: the chat stays plain.",
        ArtPlacement.SIDEBAR, 0xFF8448, 0x655A4E),
    LIGHT("light", "Light", "Long-exposure light made of glyphs, behind your threads and the chat.",
        ArtPlacement.CHAT, 0xBEAAA0, 0x74604F);

    /** The pixel that asks the most of a scrim: the brightest of the Night files, the darkest of the Paper ones. */
    fun extreme(dark: Boolean): Int = if (dark) night else paper
}

/** Where the art shows, by the wire's names. */
enum class ArtPlacement(val key: String, val label: String) {
    /** Behind the thread list and the thread. */
    CHAT("chat", "Everywhere"),
    /** The thread list alone. */
    SIDEBAR("sidebar", "Thread list"),
    /** The top of the lists and the new-thread sheet. */
    NEW_THREAD("new_thread", "New thread");

    companion object {
        fun of(key: String?): ArtPlacement? = entries.firstOrNull { it.key == key }
    }
}

/** One piece of built-in art; [credit] is who made it, for a painting. */
data class ArtPiece(val key: String, val name: String, val collection: ArtCollection, val credit: String = "") {
    /** The setting that names it: `builtin:dawn` for Classic, `builtin:<collection>/<key>` for the rest. */
    val spec: String get() = if (collection == ArtCollection.CLASSIC) "builtin:$key" else "builtin:${collection.key}/$key"
    /** Its drawable's name: a Night and a Paper version, but for Classic's. */
    val asset: String get() = "bg_${collection.key}_${key.replace('-', '_')}"
    val thumbnail: String get() = asset + "_thumb"

    companion object {
        private fun painting(key: String, name: String, credit: String) = ArtPiece(key, name, ArtCollection.PAINTINGS, credit)

        /** Every built-in piece, in the gallery's order. */
        val all: List<ArtPiece> = listOf(
            ArtPiece("dawn", "Dawn", ArtCollection.CLASSIC),
            ArtPiece("night", "Night", ArtCollection.CLASSIC),
            ArtPiece("paper", "Paper", ArtCollection.CLASSIC),
            painting("matterhorn", "Matterhorn", "Albert Bierstadt, Sunrise on the Matterhorn (after 1875). The Metropolitan Museum of Art."),
            painting("kauterskill", "Kauterskill", "Sanford Robinson Gifford, A Gorge in the Mountains (Kauterskill Clove) (1862). The Metropolitan Museum of Art."),
            painting("oxbow", "Oxbow", "Thomas Cole, View from Mount Holyoke after a Thunderstorm (The Oxbow) (1836). The Metropolitan Museum of Art."),
            painting("notch", "Notch", "Thomas Cole, A View of the Mountain Pass Called the Notch of the White Mountains (1839). National Gallery of Art."),
            painting("green-river", "Green River", "Thomas Moran, Green River Cliffs, Wyoming (1881). National Gallery of Art."),
            painting("aosta", "Aosta", "J. M. W. Turner, Valley of Aosta: Snowstorm, Avalanche, and Thunderstorm (1836–37). Art Institute of Chicago."),
            painting("keelmen", "Moonlight", "J. M. W. Turner, Keelmen Heaving in Coals by Moonlight (1835). National Gallery of Art."),
            painting("merced", "Merced", "Albert Bierstadt, Merced River, Yosemite Valley (1866). The Metropolitan Museum of Art."),
            ArtPiece("ramp", "Ramp", ArtCollection.ASCII),
            ArtPiece("braille", "Braille", ArtCollection.ASCII),
            ArtPiece("halftone", "Halftone", ArtCollection.ASCII),
            ArtPiece("dense", "Dense", ArtCollection.ASCII),
            ArtPiece("led", "LED", ArtCollection.ASCII),
            ArtPiece("streaks", "Streaks", ArtCollection.LIGHT),
            ArtPiece("aurora", "Aurora", ArtCollection.LIGHT),
            ArtPiece("window", "Window", ArtCollection.LIGHT),
            ArtPiece("switchbacks", "Switchbacks", ArtCollection.LIGHT),
        )

        /** The piece a setting names (`builtin:paintings/oxbow`, or a bare `builtin:oxbow`), if this version has it. */
        fun named(spec: String): ArtPiece? {
            if (!spec.startsWith("builtin:")) return null
            val name = spec.removePrefix("builtin:")
            return all.firstOrNull { it.spec == spec || it.key == name }
        }
    }
}

/** Where a backdrop is drawn: the thread list, a thread, Basecamp and Notes, the new-thread sheet. */
enum class ArtSurface { THREAD_LIST, THREAD, PANE, NEW_THREAD }

/** Edge to edge under the scrim, or at the top fading into the ground. */
enum class ArtStyle { FULL, HEADER }

/** The art in use: which piece, where it shows, and how much it's dimmed beyond what the text needs. */
data class ArtChoice(val piece: ArtPiece, val placement: ArtPlacement, val dim: Double) {
    /** Whether it lies behind [surface], and how. ASCII art is the thread list's, wherever it's put. */
    fun shows(surface: ArtSurface): ArtStyle? =
        when (if (piece.collection == ArtCollection.ASCII) ArtPlacement.SIDEBAR else placement) {
            ArtPlacement.CHAT -> ArtStyle.FULL
            ArtPlacement.SIDEBAR -> if (surface == ArtSurface.THREAD_LIST) ArtStyle.FULL else null
            ArtPlacement.NEW_THREAD -> if (surface == ArtSurface.THREAD) null else ArtStyle.HEADER
        }
}

/** The contrast the art leaves the text (WCAG's maths, as the computer does it). */
object Scrim {
    private const val TEXT_RATIO = 4.5
    private const val MUTED_RATIO = 3.0
    /** The most a scrim takes: the art nearly gone. */
    private const val MOST = 0.92

    /** The least alpha of [ground] over [art] (both `0xRRGGBB`) at which [text] keeps [ratio]. */
    fun alpha(art: Int, ground: Int, text: Int, ratio: Double): Double {
        fun reads(a: Double) = contrast(rgb(text), mix(rgb(art), rgb(ground), a)) >= ratio
        if (reads(0.0)) return 0.0
        if (!reads(MOST)) return MOST
        var lo = 0.0
        var hi = MOST
        repeat(24) {
            val mid = (lo + hi) / 2
            if (reads(mid)) hi = mid else lo = mid
        }
        // Rounded up a little, so the text keeps its ratio after the GPU's rounding.
        return min(hi + 0.01, MOST)
    }

    /** Dim darkens the art further; it never takes away what the text needs. */
    fun withDim(need: Double, dim: Double): Double = 1 - (1 - need.coerceIn(0.0, 1.0)) * (1 - dim.coerceIn(0.0, 0.9))

    /** The scrim over [choice]'s art on [ground] for [text] and [muted], Dim on top. */
    fun over(choice: ArtChoice, dark: Boolean, ground: Int, text: Int, muted: Int): Double {
        val extreme = choice.piece.collection.extreme(dark)
        return withDim(max(alpha(extreme, ground, text, TEXT_RATIO), alpha(extreme, ground, muted, MUTED_RATIO)), choice.dim)
    }

    fun rgb(hex: Int): DoubleArray = doubleArrayOf((hex shr 16 and 0xFF) / 255.0, (hex shr 8 and 0xFF) / 255.0, (hex and 0xFF) / 255.0)

    /** [art] with [ground] over it at [alpha], as the GPU blends them. */
    fun mix(art: DoubleArray, ground: DoubleArray, alpha: Double): DoubleArray =
        DoubleArray(3) { art[it] * (1 - alpha) + ground[it] * alpha }

    private fun luminance(c: DoubleArray): Double {
        fun lin(v: Double) = if (v <= 0.04045) v / 12.92 else ((v + 0.055) / 1.055).pow(2.4)
        return 0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
    }

    fun contrast(a: DoubleArray, b: DoubleArray): Double {
        val la = luminance(a)
        val lb = luminance(b)
        return (max(la, lb) + 0.05) / (min(la, lb) + 0.05)
    }

    fun contrast(a: Int, b: Int): Double = contrast(rgb(a), rgb(b))
}
