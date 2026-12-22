package dev.trek.mobile.ui.theme

import android.app.Activity
import android.content.Context
import android.content.ContextWrapper
import android.content.res.Configuration
import android.content.res.Resources
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.text.PlatformTextStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.LineHeightStyle
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.view.WindowCompat
import dev.trek.mobile.R
import dev.trek.mobile.model.ColorPair
import dev.trek.mobile.model.Drawn
import dev.trek.mobile.model.Look
import dev.trek.mobile.model.LookColors
import dev.trek.mobile.model.LookStore
import dev.trek.mobile.model.MapPrefs
import dev.trek.mobile.model.TextSizeChoice
import dev.trek.mobile.model.ThemeChoice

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
    /** Links in answers: a theme's accent, ember's ink in Trek's own look. */
    val link: Color = emberInk,
    /** A glass surface's own colour in the dark, where a theme's isn't Trek's. */
    val glassTint: Color = Color(0xFF28303F),
) {
    /** A warning that doesn't need the user yet: the ink, with words saying what. */
    val caution: Color get() = text
    val additions: Color get() = done
    val deletions: Color get() = failed

    /** Ember's wash behind what needs you (the Needs you block). */
    val emberWash: Color get() = ember.copy(alpha = 0.08f)
    /**
     * A glass surface's fill: buttons, chips, the bar and the composer float on it. In light it's
     * what it floats over, some way to white, as the iPhone's glass takes it.
     */
    fun glass(over: Color): Color = if (dark) glassTint.copy(alpha = 0.98f) else Color.White.copy(alpha = 0.45f).compositeOver(over).copy(alpha = 0.95f)
    /** Glass for a button on a card: lets the card's colour through, as the iPhone's material does. */
    val glassOnCard: Color get() = if (dark) text.copy(alpha = 0.15f) else Color.White.copy(alpha = 0.65f)
    val glassRim: Color get() = text.copy(alpha = if (dark) 0.10f else 0.13f)

    /** A project's badge (desktop `trek_palette::project_rgb`). */
    fun project(hue: Int): Color {
        val h = (((hue % 360) + 360) % 360).toFloat()
        return if (dark) hsl(h, 0.45f, 0.60f) else hsl(h, 0.50f, if (h in 90f..190f) 0.34f else 0.42f)
    }

    companion object {
        /** A theme's colours for light or dark: status colours stay Trek's in every one. */
        fun of(look: LookColors, dark: Boolean): TrekColors {
            fun c(p: ColorPair) = Color(0xFF000000.toInt() or p.rgb(dark)).copy(alpha = p.alpha(dark))
            val base = if (dark) Night else Paper
            if (look == LookColors.Trek) return base
            val raised = c(look.elevated)
            return base.copy(
                window = c(look.background), sidebar = c(look.grouped), surface = c(look.surface), raised = raised,
                border = c(look.border), text = c(look.foreground), muted = c(look.muted), ember = c(look.ember),
                emberInk = c(look.emberInk), onEmber = c(look.onEmber), accent = c(look.accent), onAccent = c(look.onAccent),
                link = c(look.link),
                // As far above the theme's raised ground as Trek's glass is above Night's.
                glassTint = c(look.foreground).copy(alpha = 0.12f).compositeOver(raised.copy(alpha = 1f)),
            )
        }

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
    Font(R.font.jetbrains_mono_bold, FontWeight.Bold),
)

/** The serif a theme may set the conversation (or everything) in. */
val Spectral = FontFamily(
    Font(R.font.spectral_regular, FontWeight.Normal),
    Font(R.font.spectral_medium, FontWeight.Medium),
    Font(R.font.spectral_semibold, FontWeight.SemiBold),
    Font(R.font.spectral_bold, FontWeight.Bold),
    Font(R.font.spectral_italic, FontWeight.Normal, FontStyle.Italic),
)

val Look.Face.family: FontFamily
    get() = when (this) { Look.Face.SANS -> Inter; Look.Face.MONO -> JetBrainsMono; Look.Face.SERIF -> Spectral }

/** A line's height against its size, as each face has it. */
val Look.Face.line: Float get() = when (this) { Look.Face.SANS -> 1.21f; Look.Face.MONO -> 1.32f; Look.Face.SERIF -> 1.522f }

/**
 * Trek on iPhone's text sizes (its text styles), in the look's faces and at its sizes: the same
 * sizes and weights on both phones. Trek's own look has Inter at 1.21 lines. They follow the
 * system's font size, and what reads them is drawn again when the look changes.
 */
object TrekType {
    private val trim = LineHeightStyle(LineHeightStyle.Alignment.Center, LineHeightStyle.Trim.None)
    /** The look whose faces and sizes text takes ([TrekTheme] sets it). */
    internal var look by mutableStateOf(Look.Trek)
    /** The text size picked in Settings › Appearance ([TrekTheme] sets it). */
    internal var step by mutableStateOf(TextSizeChoice.SYSTEM)

    /** The phone's own density and text scale ([TrekTheme] sets it), in dialogs and menus too. */
    internal var density by mutableStateOf(Density(1f))

    /** A symbol's points where it grows with words of its size, up to where the iPhone's bars stop. */
    @Composable
    fun grown(points: Float): Float =
        if (step == TextSizeChoice.SYSTEM) points * scale.coerceIn(1f, 21f / 17) else step.sized(points)

    /** How large text runs: what's picked in Trek, else the phone's own setting. */
    val scale: Float @Composable get() = step.scale ?: LocalDensity.current.fontScale

    private fun face(face: Look.Face, points: Float, look: Double, weight: FontWeight, extraLine: Float, exact: Boolean = false): TextStyle {
        val grown = step.sized(points, exact)
        val size = grown * look.toFloat()
        return TextStyle(
            fontFamily = face.family, fontWeight = weight, fontSize = sp(size), lineHeight = sp(size * face.line + extraLine * grown / points),
            lineHeightStyle = trim, platformStyle = PlatformTextStyle(includeFontPadding = false),
        )
    }

    /** [size] points on the phone's own scale; with a text size picked in Trek, exactly those. */
    private fun sp(size: Float): TextUnit = if (step == TextSizeChoice.SYSTEM) size.sp else with(density) { size.dp.toSp() }
    /** [points] as the text size picked takes them, for what is set by hand. */
    fun fit(points: Float): TextUnit = sp(step.sized(points))

    /** The interface's face: Inter in Trek's own look. */
    fun inter(size: Float, weight: FontWeight = FontWeight.Normal, extraLine: Float = 0f) =
        face(look.uiFont, size, look.uiScale, weight, extraLine)
    /** The conversation's (messages and answers): Journal's serif. */
    fun conversation(size: Float, weight: FontWeight = FontWeight.Normal, extraLine: Float = 0f) =
        face(look.conversationFont, size, look.conversationScale, weight, extraLine)
    /** Code, paths and commands: the same face and size in every look. */
    fun mono(size: Float, weight: FontWeight = FontWeight.Normal) = face(Look.Face.MONO, size, 1.0, weight, 0f)

    val largeTitle get() = inter(34f, FontWeight.Bold)
    val title get() = inter(28f, FontWeight.SemiBold).copy(letterSpacing = (-0.5).sp)
    val title3 get() = inter(20f, FontWeight.SemiBold)
    val headline get() = inter(17f, FontWeight.SemiBold)
    /** A thread's title in a list: the iPhone doesn't round what it grows to. */
    fun rowTitle(weight: FontWeight) = face(look.uiFont, 17f, look.uiScale, weight, 0f, exact = true)
    val body get() = inter(17f)
    /** Messages and answers in the transcript. */
    val message get() = conversation(16f, extraLine = 3f)
    val subheadline get() = inter(15f)
    val footnote get() = inter(13f)
    val caption get() = inter(12f)
    const val tabular = "tnum"
}

val LocalTrek = staticCompositionLocalOf { TrekColors.Night }

/** The look on screen and Settings › Appearance, for what draws more of them than colours. */
val LocalDrawn = staticCompositionLocalOf { Drawn(Look.Trek, null) }
/** Fewer animations: the phone's own setting, Trek's, or a theme that holds still. */
val LocalCalm = staticCompositionLocalOf { false }
/** Denser rows: Trek's own setting, or a compact theme. */
val LocalCompact = staticCompositionLocalOf { false }

object Trek {
    val colors: TrekColors @Composable get() = LocalTrek.current
    val mono get() = TrekType.mono(13f)
    /** The look on screen, its colours and its art. */
    val drawn: Drawn @Composable get() = LocalDrawn.current
    val compact: Boolean @Composable get() = LocalCompact.current
    /** A corner of [radius] in this look: square in a hard-edged theme, rounder in a soft one. */
    @Composable fun corner(radius: Float): Dp = (radius * LocalDrawn.current.look.corners.toFloat()).dp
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

/**
 * Trek's theme. With [looks] (the app), the look, light or dark, and the text size are what
 * Settings › Appearance has; without (a preview), Trek's own as the phone is set.
 */
@Composable
fun TrekTheme(looks: LookStore? = null, content: @Composable () -> Unit) {
    val store = looks ?: remember { LookStore(MapPrefs()) { false } }
    val drawn by store.drawn.collectAsState()
    val appearance by store.appearance.collectAsState()
    val system = isSystemInDarkTheme()
    val dark = when (appearance.theme) { ThemeChoice.SYSTEM -> system; ThemeChoice.DARK -> true; ThemeChoice.LIGHT -> false }
    if (TrekType.look != drawn.look) TrekType.look = drawn.look
    if (TrekType.step != appearance.textSize) TrekType.step = appearance.textSize
    val context = LocalContext.current
    val configuration = LocalConfiguration.current
    // Pictures and icons have a night version too: they follow what was chosen, not the phone.
    val shown = remember(context, configuration, dark) {
        if (dark == system) context to configuration else {
            val c = Configuration(configuration)
            c.uiMode = (c.uiMode and Configuration.UI_MODE_NIGHT_MASK.inv()) or
                (if (dark) Configuration.UI_MODE_NIGHT_YES else Configuration.UI_MODE_NIGHT_NO)
            NightContext(context, c) to c
        }
    }
    val density = LocalDensity.current
    if (TrekType.density != density) TrekType.density = density
    SystemBars(dark)
    val t = remember(drawn.look, dark) { TrekColors.of(drawn.colors, dark) }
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
    CompositionLocalProvider(
        LocalContext provides shown.first, LocalConfiguration provides shown.second,
        LocalTrek provides t, LocalDrawn provides drawn,
        LocalCalm provides (appearance.calm || drawn.look.motion == Look.Motion.STILL),
        LocalCompact provides (appearance.compact || drawn.look.density == Look.Density.COMPACT),
    ) {
        MaterialTheme(colorScheme = scheme, typography = typography(), content = content)
    }
}

/** The clock and the home bar's marks read on the ground that was chosen, not on the phone's. */
@Composable
private fun SystemBars(dark: Boolean) {
    val view = LocalView.current
    SideEffect {
        val window = view.context.activity()?.window ?: return@SideEffect
        val bars = WindowCompat.getInsetsController(window, view)
        if (bars.isAppearanceLightStatusBars == dark) bars.isAppearanceLightStatusBars = !dark
        if (bars.isAppearanceLightNavigationBars == dark) bars.isAppearanceLightNavigationBars = !dark
    }
}

/** The activity's context with other resources: what's asked of the activity still reaches it. */
private class NightContext(base: Context, configuration: Configuration) : ContextWrapper(base) {
    private val night = base.createConfigurationContext(configuration).resources
    override fun getResources(): Resources = night
}

/** The activity this context is of, through whatever wraps it. */
tailrec fun Context.activity(): Activity? = when (this) {
    is Activity -> this
    is ContextWrapper -> baseContext.activity()
    else -> null
}
