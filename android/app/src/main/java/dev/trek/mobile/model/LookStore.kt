package dev.trek.mobile.model

import dev.trek.mobile.proto.wireJson
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlin.math.abs
import kotlin.math.roundToInt

/** The phone's own appearance settings (Settings › Appearance), kept on the phone. */
object AppearanceKey {
    const val THEME = "appearance"
    const val TEXT_SIZE = "textSize"
    const val CALM = "reduceMotion"
    const val COMPACT = "compactRows"
    /** The Trek theme: `mac` (Match your Mac, the default) or a built-in's id. */
    const val TREK_THEME = "trekTheme"
    /** The background art: `mac` (the default), `none`, or a piece (`builtin:paintings/oxbow`). */
    const val BACKGROUND = "backgroundPiece"
    /** Where the phone's own Classic art shows: other collections say themselves. */
    const val PLACEMENT = "backgroundPlacement"
    /** How much the phone's own art is dimmed beyond what the text needs, 0 to 0.9. */
    const val DIM = "backgroundDim"
    /** The last look the computer sent, as it came, and the computer it came from. */
    const val MAC_LOOK = "macLook"
    const val MAC_LOOK_HOST = "macLookHost"
    /** The computer the theme follows, picked when several are paired. */
    const val LOOK_HOST = "lookHost"
    const val ICON = "appIcon"
    /** The setting that follows the paired computer. */
    const val MATCH_MAC = "mac"
}

/** Where settings are kept: the app's preferences, or a map in a test. */
interface Prefs {
    fun string(key: String): String?
    /** Null forgets it. */
    fun set(key: String, value: String?)
}

/** What "Match your Mac" draws from: the one computer it follows, and whether it has said how it looks. */
data class FollowedLook(
    /** The followed computer; null when none is paired. */
    val host: String? = null,
    /** Its snapshot has come. [look] is null then from a Trek too old to send one. */
    val heard: Boolean = false,
    val look: MacLook? = null,
    /** The other computers that have said how they look. */
    val others: List<Said> = emptyList(),
) {
    data class Said(val host: String, val look: MacLook)
}

/** A paired computer "Match your Mac" can follow, in pairing order; [heard] once its snapshot has come. */
data class LookComputer(val id: String, val name: String, val heard: Boolean = false, val look: MacLook? = null)

/**
 * The computer "Match your Mac" follows: the one picked in Settings › Appearance, else the first
 * paired. The same one whichever is connected, and whichever other screens show.
 */
fun List<LookComputer>.followed(picked: String?): LookComputer? = firstOrNull { it.id == picked } ?: firstOrNull()

/** What [LookStore] follows. */
fun List<LookComputer>.followedLook(picked: String?): FollowedLook {
    val one = followed(picked) ?: return FollowedLook()
    return FollowedLook(one.id, one.heard, one.look, mapNotNull { c ->
        c.look?.takeIf { c.id != one.id }?.let { FollowedLook.Said(c.id, it) }
    })
}

/** The look on screen, its colours, the art behind it, and whose look "Match your Mac" has. */
data class Drawn(val look: Look, val art: ArtChoice?, val mac: MacLook? = null, val macHost: String? = null) {
    val colors: LookColors = LookColors.of(look)
}

/** Settings › Appearance as it stands. */
data class Appearance(
    val theme: ThemeChoice = ThemeChoice.SYSTEM,
    val textSize: TextSizeChoice = TextSizeChoice.SYSTEM,
    val calm: Boolean = false,
    val compact: Boolean = false,
    /** A built-in's id or `mac`. */
    val trekTheme: String = AppearanceKey.MATCH_MAC,
    /** `mac`, `none`, or a piece's setting. */
    val background: String = AppearanceKey.MATCH_MAC,
    val placement: ArtPlacement = ArtPlacement.NEW_THREAD,
    val dim: Double = 0.35,
    /** The computer "Match your Mac" follows, once picked. */
    val lookHost: String? = null,
    val icon: AppIconChoice = AppIconChoice.NIGHT,
)

/** Theme names as the Mac has them: Night is dark, Paper is light. */
enum class ThemeChoice(val key: String, val label: String) {
    SYSTEM("system", "Match phone"), DARK("dark", "Night"), LIGHT("light", "Paper");

    companion object {
        fun of(key: String?): ThemeChoice = entries.firstOrNull { it.key == key } ?: SYSTEM
    }
}

/** The app icons, as the computer offers them: Night is the app's own. [alias]: its entry in the manifest. */
enum class AppIconChoice(val key: String, val label: String, val alias: String) {
    NIGHT("night", "Night", "IconNight"), PAPER("paper", "Lavender", "IconPaper"), GLASS("glass", "Glass", "IconGlass");

    companion object {
        /** An icon this version doesn't have is the app's own. */
        fun of(key: String?): AppIconChoice = entries.firstOrNull { it.key == key } ?: NIGHT
    }
}

/** Text size steps: [scale] is body text against Default; null follows the phone's own setting. */
enum class TextSizeChoice(val key: String, val label: String, val scale: Float?) {
    SYSTEM("system", "Match phone", null), SMALL("small", "Small", 15f / 17), MEDIUM("medium", "Medium", 16f / 17),
    LARGE("large", "Default", 1f), X_LARGE("xLarge", "Large", 19f / 17), XX_LARGE("xxLarge", "Larger", 21f / 17);

    companion object {
        val steps = listOf(SMALL, MEDIUM, LARGE, X_LARGE, XX_LARGE)
        fun of(key: String?): TextSizeChoice = entries.firstOrNull { it.key == key } ?: SYSTEM

        /** iOS's text styles: each one's points at Default, and its line's height at each of [steps]. */
        private val lines = listOf(
            34 to listOf(39, 40, 41, 43, 46), 28 to listOf(32, 33, 34, 37, 39), 22 to listOf(25, 26, 28, 30, 32), 20 to listOf(23, 24, 25, 28, 30),
            17 to listOf(20, 21, 22, 24, 26), 16 to listOf(19, 20, 21, 23, 25), 15 to listOf(18, 19, 20, 22, 24), 13 to listOf(16, 16, 18, 20, 22),
            12 to listOf(13, 13, 16, 19, 21), 11 to listOf(13, 13, 13, 18, 20),
        )
    }

    /**
     * Text of [size] points at this step, as the iPhone sets it: it grows as its style's line does, so
     * small words grow more than a title, to a whole point unless [exact]. [size] itself where the
     * phone's own setting decides.
     */
    fun sized(size: Float, exact: Boolean = false): Float {
        val step = steps.indexOf(this)
        if (step < 0 || this == LARGE) return size
        val line = lines.minBy { abs(it.first - size) }.second
        val grown = size * line[step] / line[2]
        return if (exact) grown else grown.roundToInt().toFloat()
    }
}

/**
 * The look the app is drawn in, and the art behind it: what Settings › Appearance picked, or the
 * paired computer's.
 */
class LookStore(private val settings: Prefs, private val isDemo: (String?) -> Boolean) {
    /** The look kept for the next launch. */
    private data class Saved(val host: String?, val look: MacLook?)

    private var saved: Saved?

    /** The followed computer's look, as it last sent it (kept, so the phone opens in it before it reconnects). */
    @Volatile var mac: MacLook?
        private set
    /**
     * The computer [mac] is from. Not always the followed one: until that answers, the look kept
     * from before stays, and with none kept another computer's stands in.
     */
    @Volatile var macHost: String?
        private set

    private val state: MutableStateFlow<Drawn>
    val drawn: StateFlow<Drawn>
    private val chosen = MutableStateFlow(read())
    val appearance: StateFlow<Appearance> = chosen.asStateFlow()

    init {
        val look = settings.string(AppearanceKey.MAC_LOOK)
            ?.let { runCatching { wireJson.decodeFromString(MacLook.serializer(), it) }.getOrNull() }
        val host = settings.string(AppearanceKey.MAC_LOOK_HOST)
        saved = if (look != null || host != null) Saved(host, look) else null
        mac = look
        macHost = host
        state = MutableStateFlow(resolved())
        drawn = state.asStateFlow()
    }

    val look: Look get() = state.value.look
    val art: ArtChoice? get() = state.value.art

    /** A built-in's id or `mac`. */
    val themeSetting: String get() = settings.string(AppearanceKey.TREK_THEME) ?: AppearanceKey.MATCH_MAC
    /** `mac`, `none`, or a piece's setting (`builtin:paintings/oxbow`). */
    val artSetting: String get() = settings.string(AppearanceKey.BACKGROUND) ?: AppearanceKey.MATCH_MAC

    /**
     * Follow one computer's look. What another sends is neither shown nor kept, but for one case:
     * nothing was ever kept and the followed one hasn't answered yet, when another's stands in
     * (and isn't kept).
     */
    @Synchronized
    fun follow(now: FollowedLook) {
        if (saved != null && isDemo(saved?.host) && !isDemo(now.host)) keep(null)
        var shown = saved
        if (now.host != null && now.heard) {
            // From a Trek too old to send a look, the last one it sent stays; never another's.
            val said = Saved(now.host, now.look ?: saved?.look.takeIf { saved?.host == now.host })
            // The demo's is kept only where no computer's is.
            if (!isDemo(said.host) || saved == null || isDemo(saved?.host)) keep(said)
            shown = said
        } else if (now.host != null && saved == null) {
            // The one standing in already goes on, whichever others answer.
            shown = (now.others.firstOrNull { it.host == macHost } ?: now.others.firstOrNull())?.let { Saved(it.host, it.look) }
        }
        macHost = shown?.host
        mac = shown?.look
        refresh()
    }

    private fun keep(look: Saved?) {
        if (look == saved) return
        saved = look
        settings.set(AppearanceKey.MAC_LOOK, look?.look?.let { wireJson.encodeToString(MacLook.serializer(), it) })
        settings.set(AppearanceKey.MAC_LOOK_HOST, look?.host)
    }

    /** Settings changed: work out the look and art again. */
    fun refresh() {
        state.value = resolved()
    }

    /** One of Settings › Appearance's settings (an [AppearanceKey]); null forgets it. */
    @Synchronized
    fun set(key: String, value: String?) {
        settings.set(key, value)
        chosen.value = read()
        refresh()
    }

    private fun read(): Appearance {
        fun on(key: String) = settings.string(key) == "true"
        return Appearance(
            ThemeChoice.of(settings.string(AppearanceKey.THEME)), TextSizeChoice.of(settings.string(AppearanceKey.TEXT_SIZE)),
            on(AppearanceKey.CALM), on(AppearanceKey.COMPACT), themeSetting, artSetting,
            ArtPlacement.of(settings.string(AppearanceKey.PLACEMENT)) ?: ArtPlacement.NEW_THREAD,
            settings.string(AppearanceKey.DIM)?.toDoubleOrNull() ?: 0.35, settings.string(AppearanceKey.LOOK_HOST),
            AppIconChoice.of(settings.string(AppearanceKey.ICON)),
        )
    }

    private fun resolved(): Drawn {
        val (look, art) = resolve(themeSetting, artSetting, mac, settings.string(AppearanceKey.PLACEMENT),
            settings.string(AppearanceKey.DIM)?.toDoubleOrNull())
        return Drawn(look, art, mac, macHost)
    }

    companion object {
        /**
         * The look and art for these settings: `mac` takes the computer's (Trek's own and no art
         * before one has said, or from one too old to); a built-in id its theme; a piece its art,
         * where the collection puts it unless [placement] says otherwise.
         */
        fun resolve(theme: String, art: String, mac: MacLook?, placement: String?, dim: Double?): Pair<Look, ArtChoice?> {
            val look = if (theme == AppearanceKey.MATCH_MAC) mac?.look ?: Look.Trek else Look.builtIn(theme) ?: Look.Trek
            val choice = when (art) {
                AppearanceKey.MATCH_MAC -> mac?.art
                "none" -> null
                else -> ArtPiece.named(art)?.let { piece ->
                    ArtChoice(piece, piece.collection.placement ?: ArtPlacement.of(placement) ?: ArtPlacement.NEW_THREAD,
                        (dim ?: 0.35).coerceIn(0.0, 0.9))
                }
            }
            return look to choice
        }
    }
}

/** Settings kept nowhere: a preview's, a test's. */
class MapPrefs : Prefs {
    private val kept = java.util.concurrent.ConcurrentHashMap<String, String>()
    override fun string(key: String): String? = kept[key]
    override fun set(key: String, value: String?) {
        if (value == null) kept.remove(key) else kept[key] = value
    }
}

/** What Settings › Appearance says of the followed computer and the look on screen. */
class AppearanceWords(private val drawn: Drawn, private val followed: LookComputer?) {
    private val name = followed?.name ?: "your Mac"
    /** What "Match your Mac" shows is the followed computer's own, not what stands in until it answers. */
    private val known = drawn.macHost != null && drawn.macHost == followed?.id

    val theme: String
        get() = if (known) "${drawn.mac?.theme?.name ?: Look.Trek.name} on $name"
        else "${drawn.mac?.theme?.name ?: "Trek's own look"} until $name says which it has on"

    val art: String
        get() = (drawn.mac?.art?.piece?.name ?: "None").let { if (known) "$it on $name" else "$it until $name says which it has" }

    /** The theme a computer has on, as it last said. */
    fun lookOf(computer: LookComputer): String =
        (computer.look ?: drawn.mac.takeIf { drawn.macHost == computer.id })?.theme?.name
            ?: if (computer.heard) Look.Trek.name else "Its theme shows once it connects"

    /** [system]: the phone's own setting is on. */
    fun motion(system: Boolean): String = when {
        system -> "Android already reduces motion"
        drawn.look.motion == Look.Motion.STILL -> "${drawn.look.name} holds still already"
        else -> "The hiker stands still; nothing shimmers or breathes"
    }

    val compact: String
        get() = if (drawn.look.density == Look.Density.COMPACT) "${drawn.look.name} has them compact already" else "Fit more threads on the list"

    companion object {
        fun placement(piece: ArtPiece, chosen: ArtPlacement): String = when (piece.collection.placement ?: chosen) {
            ArtPlacement.CHAT -> "Behind your threads and the chat."
            ArtPlacement.SIDEBAR -> "Behind the thread list. Threads stay plain."
            ArtPlacement.NEW_THREAD -> "At the top of your threads, Basecamp and Notes, and behind a new thread."
        }

        /** The line under Settings' Appearance row. */
        fun summary(a: Appearance): String =
            "${a.theme.label} · ${a.icon.label} icon · " + if (a.textSize == TextSizeChoice.SYSTEM) "phone's text size" else "${a.textSize.label} text"
    }
}
