package dev.trek.mobile.model

import kotlinx.serialization.Serializable

/*
 * Trek themes on the phone, as the iPhone has them (ios/Trek/Design/Looks.swift): the computer's
 * whole looks (crates/trek-core/src/themes.rs and its themes/ files). A theme's nine colours become the
 * app's palette for light and dark, its fonts the interface's and the conversation's, its sizes a
 * scale on the text sizes, its corners a scale on the radii. Settings › Appearance picks one, or
 * "Match your Mac", which draws whatever theme the paired computer has on, from the snapshot's look.
 */

/** A Trek theme as the phone draws it. */
data class Look(
    val id: String,
    val name: String,
    val description: String = "",
    val mode: Mode = Mode.ANY,
    val uiFont: Face = Face.SANS,
    val conversationFont: Face = Face.SANS,
    /** Points on the computer: Trek's own are 14 and 14.5. */
    val uiSize: Double = TREK_UI_SIZE,
    val conversationSize: Double = TREK_CONVERSATION_SIZE,
    /** Every corner's radius against Trek's: 0 square, 1 as designed, up to 2. */
    val corners: Double = 1.0,
    val density: Density = Density.REGULAR,
    val motion: Motion = Motion.STANDARD,
    val dark: Palette = Palette(),
    val light: Palette = Palette(),
    /** The art it comes with, for "Match your Mac"; the phone's own background setting decides otherwise. */
    val art: String? = null,
) {
    enum class Mode(val key: String) { DARK("dark"), LIGHT("light"), ANY("any") }

    /** The families a theme may set text in: the ones Trek ships everywhere. */
    enum class Face(val key: String) { SANS("sans"), MONO("mono"), SERIF("serif") }
    enum class Density(val key: String) { COMPACT("compact"), REGULAR("regular"), ROOMY("roomy") }

    /** [scale] is how long every animation takes against its designed time ([dev.trek.mobile.ui.theme.LookPace]); still is none at all. */
    enum class Motion(val key: String, val scale: Double) {
        STILL("still", 0.0), BRISK("brisk", 0.75), STANDARD("standard", 1.0), CALM("calm", 1.35)
    }

    /** A theme's colours for light or dark, each `0xRRGGBBAA`. What it leaves out is Night's or Paper's. */
    data class Palette(
        val accent: Long? = null,
        val onAccent: Long? = null,
        val window: Long? = null,
        val sidebar: Long? = null,
        val surface: Long? = null,
        val raised: Long? = null,
        val text: Long? = null,
        val muted: Long? = null,
        val border: Long? = null,
    ) {
        val isEmpty: Boolean get() = this == Palette()

        /** The wire's keys and `#RRGGBBAA` strings; nothing for an empty palette. */
        fun hex(): Map<String, String>? = listOf(
            "accent" to accent, "on_accent" to onAccent, "window" to window, "sidebar" to sidebar, "surface" to surface,
            "raised" to raised, "text" to text, "muted" to muted, "border" to border,
        ).mapNotNull { (k, v) -> v?.let { k to "#%08X".format(it) } }.toMap().ifEmpty { null }

        companion object {
            /** From a theme file's `"#RRGGBB"` and `"#RRGGBBAA"` strings: what isn't a colour is left out. */
            fun of(hex: Map<String, String>?): Palette {
                fun c(key: String) = hex?.get(key)?.let(::colour)
                return Palette(
                    accent = c("accent"), onAccent = c("on_accent"), window = c("window"), sidebar = c("sidebar"),
                    surface = c("surface"), raised = c("raised"), text = c("text"), muted = c("muted"), border = c("border"),
                )
            }
        }
    }

    fun palette(dark: Boolean): Palette = if (dark) this.dark else light

    /** The interface's and the conversation's text against Trek's, on top of the system's font size. */
    val uiScale: Double get() = uiSize / TREK_UI_SIZE
    val conversationScale: Double get() = conversationSize / TREK_CONVERSATION_SIZE

    companion object {
        const val TREK_UI_SIZE = 14.0
        const val TREK_CONVERSATION_SIZE = 14.5

        /** `#RRGGBB` or `#RRGGBBAA` as `0xRRGGBBAA`. */
        fun colour(text: String): Long? {
            val t = text.trim()
            if (!t.startsWith("#")) return null
            val hex = t.drop(1)
            if (!hex.all { it in '0'..'9' || it in 'a'..'f' || it in 'A'..'F' }) return null
            return when (hex.length) {
                6 -> (hex.toLong(16) shl 8) or 0xFF
                8 -> hex.toLong(16)
                else -> null
            }
        }

        private fun palette(accent: String, onAccent: String, window: String, sidebar: String, surface: String, raised: String,
                            text: String, muted: String, border: String) = Palette(
            colour(accent), colour(onAccent), colour(window), colour(sidebar), colour(surface), colour(raised),
            colour(text), colour(muted), colour(border),
        )

        /** Trek's own: Night and Paper as designed. */
        val Trek = Look(id = "trek", name = "Trek", description = "Night and Paper, as Trek comes.")

        /** crates/trek-core/themes/console.toml. */
        val Console = Look(
            id = "console", name = "Console",
            description = "Every word in monospace, square corners, phosphor green on soft black.",
            mode = Mode.DARK, uiFont = Face.MONO, conversationFont = Face.MONO, uiSize = 13.0, conversationSize = 13.5,
            corners = 0.25, density = Density.COMPACT, motion = Motion.BRISK,
            dark = palette("#6BDB9A", "#06140C", "#0B0D0C", "#0E1110", "#151A18", "#121615", "#D4DDD7", "#7C8A82", "#222A26"),
            light = palette("#17804A", "#FFFFFF", "#F6F6F1", "#EEEEE7", "#E9EAE2", "#FBFBF7", "#1A1E1B", "#646B65", "#DADBD1"),
        )

        /** crates/trek-core/themes/journal.toml. */
        val Journal = Look(
            id = "journal", name = "Journal",
            description = "Warm paper, the conversation set in a serif, olive-ink accents.",
            mode = Mode.LIGHT, uiFont = Face.SANS, conversationFont = Face.SERIF, uiSize = 15.0, conversationSize = 16.0,
            corners = 1.25, density = Density.ROOMY, motion = Motion.CALM,
            dark = palette("#B7C77E", "#141A06", "#14110E", "#191612", "#221E19", "#1D1915", "#ECE4D8", "#9B9082", "#2E2922"),
            light = palette("#56692A", "#FFFFFF", "#FBF8F2", "#F3EEE5", "#F0EAE0", "#FFFDF9", "#231E19", "#776C61", "#E4DACC"),
        )

        /** crates/trek-core/themes/alpenglow.toml. */
        val Alpenglow = Look(
            id = "alpenglow", name = "Alpenglow",
            description = "Sunrise on the Matterhorn behind the chat, dusk-blue chrome, an alpenglow-pink accent.",
            mode = Mode.DARK, uiFont = Face.SANS, conversationFont = Face.SANS, uiSize = 14.0, conversationSize = 14.5,
            corners = 1.5, density = Density.REGULAR, motion = Motion.CALM,
            dark = palette("#F29BC4", "#2A0A1A", "#0C0F1C", "#0F1324", "#191E34", "#151A2D", "#ECEAF3", "#9799B3", "#272D48"),
            light = palette("#A3306E", "#FFFFFF", "#FBF6F0", "#F5EEE6", "#EFE6DB", "#FFFBF6", "#2A2320", "#7A6D63", "#E3D7C8"),
            art = "builtin:paintings/matterhorn",
        )

        /** Trek's own first, then the ones it ships, as the computer lists them. */
        val builtIn: List<Look> = listOf(Trek, Console, Journal, Alpenglow)
        fun builtIn(id: String): Look? = builtIn.firstOrNull { it.id == id }
    }
}

/**
 * The snapshot's look: the computer's Trek theme, whole, and its background art (docs/MOBILE.md).
 * Enumerations come as strings: one this version doesn't know reads as the nearest it does.
 */
@Serializable
data class MacLook(
    val theme: Theme,
    /** Built-in art (`builtin:…`); none for no art or a picture of the user's own. */
    val background: String? = null,
    /** `chat`, `sidebar` or `new_thread`. */
    val placement: String? = null,
    val dim: Double? = null,
) {
    @Serializable
    data class Theme(
        val id: String,
        val name: String,
        val description: String? = null,
        val mode: String? = null,
        val ui_font: String? = null,
        val conversation_font: String? = null,
        val ui_size: Double? = null,
        val conversation_size: Double? = null,
        val corners: Double? = null,
        val density: String? = null,
        val motion: String? = null,
        val dark: Map<String, String>? = null,
        val light: Map<String, String>? = null,
    )

    /** The theme as the phone draws it: values out of the computer's ranges are brought into them. */
    val look: Look
        get() {
            fun clamp(v: Double?, lo: Double, hi: Double, fallback: Double) =
                if (v == null || !v.isFinite()) fallback else v.coerceIn(lo, hi)
            val t = theme
            return Look(
                id = t.id, name = t.name, description = t.description.orEmpty(),
                mode = Look.Mode.entries.firstOrNull { it.key == t.mode } ?: Look.Mode.ANY,
                uiFont = Look.Face.entries.firstOrNull { it.key == t.ui_font } ?: Look.Face.SANS,
                conversationFont = Look.Face.entries.firstOrNull { it.key == t.conversation_font } ?: Look.Face.SANS,
                uiSize = clamp(t.ui_size, 11.0, 18.0, Look.TREK_UI_SIZE),
                conversationSize = clamp(t.conversation_size, 12.0, 22.0, Look.TREK_CONVERSATION_SIZE),
                corners = clamp(t.corners, 0.0, 2.0, 1.0),
                density = Look.Density.entries.firstOrNull { it.key == t.density } ?: Look.Density.REGULAR,
                motion = Look.Motion.entries.firstOrNull { it.key == t.motion } ?: Look.Motion.STANDARD,
                dark = Look.Palette.of(t.dark), light = Look.Palette.of(t.light), art = background,
            )
        }

    /** The art and where it shows, as the computer has it. */
    val art: ArtChoice?
        get() {
            val piece = background?.let(ArtPiece::named) ?: return null
            return ArtChoice(piece, ArtPlacement.of(placement) ?: ArtPlacement.NEW_THREAD, (dim ?: 0.35).coerceIn(0.0, 0.9))
        }

    companion object {
        /** A built-in theme and art as a computer sends them (the demo's). */
        fun of(look: Look, art: ArtChoice?) = MacLook(
            theme = Theme(
                id = look.id, name = look.name, description = look.description, mode = look.mode.key,
                ui_font = look.uiFont.key, conversation_font = look.conversationFont.key, ui_size = look.uiSize,
                conversation_size = look.conversationSize, corners = look.corners, density = look.density.key,
                motion = look.motion.key, dark = look.dark.hex(), light = look.light.hex(),
            ),
            background = art?.piece?.spec, placement = art?.placement?.key, dim = art?.dim,
        )
    }
}

/** One role's colour in Paper (light) and Night (dark), `0xRRGGBB` with its alpha apart. */
data class ColorPair(val light: Int, val dark: Int, val lightAlpha: Float = 1f, val darkAlpha: Float = 1f) {
    fun rgb(dark: Boolean): Int = if (dark) this.dark else light
    fun alpha(dark: Boolean): Float = if (dark) darkAlpha else lightAlpha
}

/** The app's palette for a look: its colours where it sets them, Night's and Paper's where not. */
data class LookColors(
    val background: ColorPair,
    /** Behind grouped lists (Settings): the sidebar in light, the window in dark. */
    val grouped: ColorPair,
    val surface: ColorPair,
    val elevated: ColorPair,
    val border: ColorPair,
    val foreground: ColorPair,
    val muted: ColorPair,
    /** What needs you and the one main button: the same in every look. */
    val ember: ColorPair,
    val onEmber: ColorPair,
    val emberInk: ColorPair,
    /** The look's own accent: what's picked or switched on, never what needs you. */
    val accent: ColorPair,
    val onAccent: ColorPair,
    val link: ColorPair,
) {
    companion object {
        /** Trek's own (Paper, Night). */
        val Trek = LookColors(
            background = ColorPair(0xFFFFFF, 0x0A101C),
            grouped = ColorPair(0xF4F6FA, 0x0A101C),
            surface = ColorPair(0xEFF2F7, 0x131B2C),
            elevated = ColorPair(0xFFFFFF, 0x131B2C),
            border = ColorPair(0xE1E6EE, 0x223049),
            foreground = ColorPair(0x171B24, 0xE3E8F2),
            muted = ColorPair(0x5F6880, 0x8A97B0),
            ember = ColorPair(0xEE5A24, 0xFF7A3D),
            onEmber = ColorPair(0x1F1714, 0x1D1A2C),
            emberInk = ColorPair(0xC23F0F, 0xFF7A3D),
            accent = ColorPair(0x171B24, 0xE3E8F2),
            onAccent = ColorPair(0xFFFFFF, 0x0A101C),
            link = ColorPair(0xC23F0F, 0xFF7A3D),
        )

        /** [look]'s colours, as the computer makes its own from them (themes.rs's `colours`). */
        fun of(look: Look): LookColors {
            val t = Trek
            fun pick(base: ColorPair, opaque: Boolean = false, key: (Look.Palette) -> Long?): ColorPair {
                var p = base
                key(look.light)?.let { p = p.copy(light = (it shr 8).toInt(), lightAlpha = if (opaque) 1f else (it and 0xFF) / 255f) }
                key(look.dark)?.let { p = p.copy(dark = (it shr 8).toInt(), darkAlpha = if (opaque) 1f else (it and 0xFF) / 255f) }
                return p
            }
            val background = pick(t.background, opaque = true) { it.window }
            val accent = pick(t.accent, opaque = true) { it.accent }
            var onAccent = pick(t.onAccent, opaque = true) { it.onAccent }
            // An accent with no colour for text on it: white if that reads, else near-black.
            fun readable(on: Int) = if (Scrim.contrast(on, 0xFFFFFF) >= 3) 0xFFFFFF else 0x111111
            if (look.light.accent != null && look.light.onAccent == null) onAccent = onAccent.copy(light = readable(accent.light))
            if (look.dark.accent != null && look.dark.onAccent == null) onAccent = onAccent.copy(dark = readable(accent.dark))
            return LookColors(
                background = background,
                grouped = pick(t.grouped, opaque = true) { it.sidebar }.copy(dark = background.dark),
                surface = pick(t.surface) { it.surface },
                elevated = pick(t.elevated) { it.raised },
                border = pick(t.border) { it.border },
                foreground = pick(t.foreground) { it.text },
                muted = pick(t.muted) { it.muted },
                ember = t.ember, onEmber = t.onEmber, emberInk = t.emberInk,
                accent = accent, onAccent = onAccent,
                link = pick(t.link, opaque = true) { it.accent },
            )
        }
    }
}
