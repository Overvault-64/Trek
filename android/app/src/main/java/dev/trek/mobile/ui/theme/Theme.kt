package dev.trek.mobile.ui.theme

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.PlatformTextStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.LineHeightStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp
import dev.trek.mobile.R

/**
 * Trek's colours, as Trek on iPhone has them (docs/COLOUR.md): Night is navy, Paper is cool white.
 * Each colour has one meaning: ember is "needs you" (and Send and the actions on what needs you),
 * blue is working, red is what broke (a ring), emerald is done and unseen. What's picked or on is
 * the ink. There is no amber.
 */
@Immutable
data class TrekColors(
    val window: Color,
    val sidebar: Color,
    val surface: Color,
    val raised: Color,
    val border: Color,
    val text: Color,
    val muted: Color,
    /** What needs you, as a dot, mark or fill. */
    val ember: Color,
    /** Ember as words and links: deeper on Paper, so it reads at body size. */
    val emberInk: Color,
    /** Text on an ember fill: dark in both modes (white on ember is never used). */
    val onEmber: Color,
    val working: Color,
    /** What's picked or switched on: the ink in Trek's own look. Never what needs you. */
    val accent: Color,
    val onAccent: Color,
    val failed: Color,
    val done: Color,
    val danger: Color,
    val plan: Color,
    val projectLetters: Color,
    val dark: Boolean,
) {
    /** A warning that doesn't need the user yet: the ink, with words saying what. */
    val caution: Color get() = text
    val additions: Color get() = done
    val deletions: Color get() = failed

    /** Ember's wash behind what needs you (the Needs you block). */
    val emberWash: Color get() = ember.copy(alpha = 0.08f)
    /** A glass surface's fill: buttons, chips, the bar and the composer float on it. */
    // In light, the ground's own grey-white, as the iPhone's glass takes it, not a white disc.
    val glass: Color get() = if (dark) Color(0xFF28303F).copy(alpha = 0.96f) else sidebar.copy(alpha = 0.94f)
    /** Glass for a button on a card: lets the card's colour through, as the iPhone's material does. */
    val glassOnCard: Color get() = if (dark) text.copy(alpha = 0.15f) else Color.White.copy(alpha = 0.65f)
    val glassRim: Color get() = text.copy(alpha = if (dark) 0.10f else 0.13f)

    /** A project's badge (desktop `trek_palette::project_rgb`). */
    fun project(hue: Int): Color {
        val h = (((hue % 360) + 360) % 360).toFloat()
        return if (dark) hsl(h, 0.45f, 0.60f) else hsl(h, 0.50f, if (h in 90f..190f) 0.34f else 0.42f)
    }

    companion object {
        val Night = TrekColors(
            window = Color(0xFF0A101C), sidebar = Color(0xFF0A101C), surface = Color(0xFF131B2C),
            raised = Color(0xFF131B2C), border = Color(0xFF223049), text = Color(0xFFE3E8F2),
            muted = Color(0xFF8A97B0), ember = Color(0xFFFF7A3D), emberInk = Color(0xFFFF7A3D),
            onEmber = Color(0xFF1D1A2C), working = Color(0xFF7DB3FF), accent = Color(0xFFE3E8F2),
            onAccent = Color(0xFF0A101C), failed = Color(0xFFFF5A5F), done = Color(0xFF3FCF8E),
            danger = Color(0xFFD93A3F), plan = Color(0xFF8B8CFF), projectLetters = Color(0xFF0E0F14), dark = true,
        )
        val Paper = TrekColors(
            window = Color(0xFFFFFFFF), sidebar = Color(0xFFF4F6FA), surface = Color(0xFFEFF2F7),
            raised = Color(0xFFFFFFFF), border = Color(0xFFE1E6EE), text = Color(0xFF171B24),
            muted = Color(0xFF5F6880), ember = Color(0xFFEE5A24), emberInk = Color(0xFFC23F0F),
            onEmber = Color(0xFF1F1714), working = Color(0xFF2563C9), accent = Color(0xFF171B24),
            onAccent = Color(0xFFFFFFFF), failed = Color(0xFFCC343A), done = Color(0xFF177D4E),
            danger = Color(0xFFD93A3F), plan = Color(0xFF5B5BD6), projectLetters = Color(0xFFFFFFFF), dark = false,
        )
    }
}

/** HSL to a colour, as the desktop's `hsl()` does. */
fun hsl(h: Float, s: Float, l: Float): Color {
    val c = (1 - kotlin.math.abs(2 * l - 1)) * s
    val hp = h / 60f
    val x = c * (1 - kotlin.math.abs(hp % 2 - 1))
    val (r, g, b) = when {
        hp < 1 -> Triple(c, x, 0f)
        hp < 2 -> Triple(x, c, 0f)
        hp < 3 -> Triple(0f, c, x)
        hp < 4 -> Triple(0f, x, c)
        hp < 5 -> Triple(x, 0f, c)
        else -> Triple(c, 0f, x)
    }
    val m = l - c / 2
    return Color(r + m, g + m, b + m)
}

val Inter = FontFamily(
    Font(R.font.inter_regular, FontWeight.Normal),
    Font(R.font.inter_medium, FontWeight.Medium),
    Font(R.font.inter_semibold, FontWeight.SemiBold),
    Font(R.font.inter_bold, FontWeight.Bold),
)

val JetBrainsMono = FontFamily(
    Font(R.font.jetbrains_mono_regular, FontWeight.Normal),
    Font(R.font.jetbrains_mono_medium, FontWeight.Medium),
    Font(R.font.jetbrains_mono_semibold, FontWeight.SemiBold),
)

/**
 * Trek on iPhone's text sizes (its text styles), in Inter at 1.21 lines: the same sizes and weights
 * on both phones. They follow the system's font size.
 */
object TrekType {
    private val trim = LineHeightStyle(LineHeightStyle.Alignment.Center, LineHeightStyle.Trim.None)
    fun inter(size: Float, weight: FontWeight = FontWeight.Normal, extraLine: Float = 0f) = TextStyle(
        fontFamily = Inter, fontWeight = weight, fontSize = size.sp, lineHeight = (size * 1.21f + extraLine).sp,
        lineHeightStyle = trim, platformStyle = PlatformTextStyle(includeFontPadding = false),
    )
    fun mono(size: Float, weight: FontWeight = FontWeight.Normal) = TextStyle(
        fontFamily = JetBrainsMono, fontWeight = weight, fontSize = size.sp, lineHeight = (size * 1.32f).sp,
        lineHeightStyle = trim, platformStyle = PlatformTextStyle(includeFontPadding = false),
    )
    val largeTitle = inter(34f, FontWeight.Bold).copy(letterSpacing = (-0.4).sp)
    val title = inter(28f, FontWeight.SemiBold).copy(letterSpacing = (-0.5).sp)
    val title3 = inter(20f, FontWeight.SemiBold)
    val headline = inter(17f, FontWeight.SemiBold)
    val body = inter(17f)
    /** Messages and answers in the transcript. */
    val message = inter(16f, extraLine = 3f)
    val subheadline = inter(15f)
    val footnote = inter(13f)
    val caption = inter(12f)
    val tabular = "tnum"
}

val LocalTrek = staticCompositionLocalOf { TrekColors.Night }

object Trek {
    val colors: TrekColors @Composable get() = LocalTrek.current
    val mono = TrekType.mono(13f)
}

/** Material's slots, set to Trek on iPhone's sizes: whatever draws with them draws as Trek does. */
private fun typography(): Typography = Typography(
    displayLarge = TrekType.inter(40f, FontWeight.Bold), displayMedium = TrekType.largeTitle, displaySmall = TrekType.title,
    headlineLarge = TrekType.largeTitle,
    headlineMedium = TrekType.title,
    headlineSmall = TrekType.inter(22f, FontWeight.SemiBold),
    titleLarge = TrekType.title3,
    titleMedium = TrekType.headline,
    titleSmall = TrekType.inter(15f, FontWeight.SemiBold),
    bodyLarge = TrekType.body,
    bodyMedium = TrekType.subheadline,
    bodySmall = TrekType.footnote,
    labelLarge = TrekType.inter(17f, FontWeight.SemiBold),
    labelMedium = TrekType.inter(13f, FontWeight.Medium),
    labelSmall = TrekType.inter(11f, FontWeight.SemiBold),
)

@Composable
fun TrekTheme(dark: Boolean = isSystemInDarkTheme(), content: @Composable () -> Unit) {
    val t = if (dark) TrekColors.Night else TrekColors.Paper
    val scheme = if (dark) {
        darkColorScheme(
            primary = t.accent, onPrimary = t.onAccent, secondary = t.accent, onSecondary = t.onAccent,
            background = t.window, onBackground = t.text, surface = t.window, onSurface = t.text,
            surfaceVariant = t.surface, onSurfaceVariant = t.muted, surfaceContainer = t.sidebar,
            surfaceContainerLow = t.sidebar, surfaceContainerHigh = t.raised, surfaceContainerHighest = t.raised,
            outline = t.border, outlineVariant = t.border, error = t.failed, onError = t.onAccent,
        )
    } else {
        lightColorScheme(
            primary = t.accent, onPrimary = t.onAccent, secondary = t.accent, onSecondary = t.onAccent,
            background = t.window, onBackground = t.text, surface = t.window, onSurface = t.text,
            surfaceVariant = t.surface, onSurfaceVariant = t.muted, surfaceContainer = t.sidebar,
            surfaceContainerLow = t.sidebar, surfaceContainerHigh = t.raised, surfaceContainerHighest = t.raised,
            outline = t.border, outlineVariant = t.border, error = t.failed, onError = t.onAccent,
        )
    }
    CompositionLocalProvider(LocalTrek provides t) {
        MaterialTheme(colorScheme = scheme, typography = typography(), content = content)
    }
}
