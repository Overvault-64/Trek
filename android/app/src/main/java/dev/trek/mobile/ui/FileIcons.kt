package dev.trek.mobile.ui

import android.annotation.SuppressLint
import android.content.Context
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import dev.trek.mobile.proto.wireJson
import dev.trek.mobile.ui.theme.Trek
import java.util.concurrent.ConcurrentHashMap
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlinx.serialization.Serializable

/**
 * Catppuccin's file and folder icons (https://github.com/catppuccin/zed-icons, MIT; the licence is
 * android/LICENSE-Catppuccin.txt), as the computer and the iPhone draw them. `script/file-icons.py`
 * imports them: each is a vector drawable `fi_<icon>`, Latte in `drawable` for light and Mocha in
 * `drawable-night` for dark, and `assets/file-icons.json` says which goes with what.
 */
object FileIcons {
    /** Which icon goes with a name. */
    @Serializable
    data class Map(
        /** Whole file names (`Cargo.toml`, `README.md`). */
        val names: kotlin.collections.Map<String, String> = emptyMap(),
        /** Suffixes after a dot (`rs`, `component.ts`), and some whole names (`Dockerfile`). */
        val suffixes: kotlin.collections.Map<String, String> = emptyMap(),
        /** Folder names; `<icon>_open` is the open one. */
        val folders: kotlin.collections.Map<String, String> = emptyMap(),
    ) {
        /** Looks `key` up as written, then in lower case. */
        private fun find(table: kotlin.collections.Map<String, String>, key: String) = table[key] ?: table[key.lowercase()]

        /** The icon for a file at `path`: by its whole name, then its suffixes, longest first. */
        fun file(path: String): String {
            val name = lastName(path)
            (find(names, name) ?: find(suffixes, name))?.let { return it }
            var rest = name
            while (true) {
                val dot = rest.indexOf('.')
                if (dot < 0) break
                rest = rest.substring(dot + 1)
                find(suffixes, rest)?.let { return it }
            }
            return "_file"
        }

        /** The icon for the folder at `path` (`src`, `docs`, `.github`), open or closed. */
        fun folder(path: String, open: Boolean = false): String {
            val icon = find(folders, lastName(path)) ?: "_folder"
            return if (open) "${icon}_open" else icon
        }

        /** A file's icon, or a folder's when `path` ends in "/". */
        fun any(path: String): String = if (path.endsWith("/")) folder(path) else file(path)
    }

    @Volatile private var loaded: Map? = null
    private val ids = ConcurrentHashMap<String, Int>()

    fun lastName(path: String): String {
        val trimmed = path.removeSuffix("/")
        return trimmed.split('/').lastOrNull { it.isNotEmpty() } ?: trimmed
    }

    /** The map in the app's assets, read once. */
    fun map(context: Context): Map = loaded ?: synchronized(this) {
        loaded ?: runCatching {
            context.assets.open("file-icons.json").use { wireJson.decodeFromString<Map>(it.readBytes().decodeToString()) }
        }.getOrDefault(Map()).also { loaded = it }
    }

    /** The drawable's name for `icon` (`folder_azure-devops` → `fi_folder_azure_devops`), as the import names it. */
    fun resourceName(icon: String): String = "fi_" + icon.lowercase().replace(Regex("[^a-z0-9_]"), "_")

    /** The drawable for `icon`, or the plain file's. */
    @SuppressLint("DiscouragedApi") // 623 icons, named by the map: looked up once each.
    fun drawable(context: Context, icon: String): Int = ids.getOrPut(icon) {
        val res = context.resources
        res.getIdentifier(resourceName(icon), "drawable", context.packageName).takeIf { it != 0 }
            ?: res.getIdentifier("fi__file", "drawable", context.packageName)
    }
}

/** A file's icon (`file_icon::badge`): Catppuccin's for its name or type, a folder's when the path ends in "/". */
@Composable
fun FileBadge(path: String, size: Dp = 14.dp, modifier: Modifier = Modifier) {
    val context = LocalContext.current
    val id = remember(path) { FileIcons.drawable(context, FileIcons.map(context).any(path)) }
    Image(painterResource(id), contentDescription = null, modifier = modifier.size(size))
}

/** A folder's icon (`file_icon::folder`), open or closed. */
@Composable
fun FolderIcon(path: String, open: Boolean = false, size: Dp = 14.dp, modifier: Modifier = Modifier) {
    val context = LocalContext.current
    val id = remember(path, open) { FileIcons.drawable(context, FileIcons.map(context).folder(path, open)) }
    Image(painterResource(id), contentDescription = null, modifier = modifier.size(size))
}

/**
 * A file's type as the computer badges it (`file_icon::file_type`): its colour (none: neutral, for
 * plain files and lockfiles), and whether it's a folder or a lockfile.
 */
data class FileType(val fill: Int?, val folder: Boolean = false, val lock: Boolean = false) {
    companion object {
        val plain = FileType(null)
        private val lockfiles = setOf("package-lock.json", "pnpm-lock.yaml", "npm-shrinkwrap.json", "go.sum")

        fun of(path: String): FileType {
            if (path.endsWith("/")) return FileType(null, folder = true)
            val name = (path.split('/').lastOrNull() ?: path).lowercase()
            if (name.endsWith(".lock") || name in lockfiles) return FileType(null, lock = true)
            val dot = name.lastIndexOf('.')
            if (dot <= 0) return when (name) {
                "makefile", "dockerfile", "justfile" -> FileType(0x4E9A2E)
                else -> plain
            }
            val fill = when (name.substring(dot + 1)) {
                "rs" -> 0xC8572D
                "ts", "tsx", "mts", "cts" -> 0x3178C6
                "js", "jsx", "mjs", "cjs" -> 0xF0D23C
                "py", "pyi" -> 0x3572A5
                "go" -> 0x00A3CC
                "swift" -> 0xF05138
                "kt", "kts" -> 0x7F52FF
                "java" -> 0xB07219
                "rb" -> 0xCC342D
                "md", "mdx", "markdown" -> 0x56677A
                "json", "jsonc", "json5" -> 0xD9B23A
                "toml" -> 0x9C4A26
                "yaml", "yml" -> 0xB8466A
                "html", "htm" -> 0xE34C26
                "css", "scss", "sass", "less" -> 0x6B45B5
                "sh", "bash", "zsh", "fish" -> 0x4E9A2E
                "sql" -> 0x336791
                "png", "jpg", "jpeg", "gif", "svg", "webp", "ico", "heic", "bmp", "tiff", "avif" -> 0x8E6CC9
                else -> null
            }
            return FileType(fill)
        }

        /**
         * Whether inline code reads as a file or folder (and gets a file chip) rather than code: no
         * spaces or call syntax, and a known type, a lockfile, or a path with a slash.
         */
        fun looksLikePath(s: String): Boolean {
            if (s.length <= 1 || s.length >= 160 || s.any { it.isWhitespace() || it in "()[]{}=<>,;'\"|*$!?@`" }) return false
            if (s.startsWith("-") || s.startsWith("http") || s.all { it == '.' || it == '/' }) return false
            if (of(s).fill != null) return true
            val name = (s.split('/').lastOrNull() ?: s).lowercase()
            if (name in lockfiles || name in setOf("cargo.lock", "yarn.lock", "gemfile.lock", "poetry.lock", "flake.lock", "composer.lock", "bun.lock")) return true
            // A path: `src/net/`, `crates/trek-app/src`, `./build` (not `a/b` fractions or `and/or`).
            if ('/' in s) {
                val parts = s.split('/').filter { it.isNotEmpty() }
                return s.endsWith("/") || s.startsWith("./") || s.startsWith("~/") || s.startsWith("/") || parts.size >= 3 ||
                    parts.lastOrNull()?.contains('.') == true
            }
            return false
        }
    }
}

/**
 * A file chip's colours (`file_icon::tint_in`): a wash of the type's colour behind the name, a rim
 * of it, and the name in a shade of it that reads on Night and Paper. Plain files stay neutral.
 */
data class FileTint(val fill: Color, val edge: Color, val ink: Color) {
    companion object {
        fun neutral(text: Color) = FileTint(text.copy(alpha = 0.06f), text.copy(alpha = 0.14f), text.copy(alpha = 0.9f))

        fun of(path: String, dark: Boolean, text: Color, projectHue: Int? = null): FileTint {
            val type = FileType.of(path)
            type.fill?.let { rgb -> return Hsl.from(rgb).let { (h, s, l) -> of(h, s, l, dark) } }
            if (type.folder && projectHue != null) return of(((projectHue % 360 + 360) % 360) / 360.0, 0.55, 0.5, dark)
            return neutral(text)
        }

        /** `tint_in`, for the look in use. */
        fun of(h: Double, s: Double, l: Double, dark: Boolean): FileTint {
            // Yellows through cyans are bright for their shade: on paper their ink comes down further.
            val bright = h >= 0.09 && h < 0.55
            val inkS = min(s, 0.75)
            val inkLight = if (bright) 0.26 else 0.34 - max(l - 0.5, 0.0) * 0.3
            return FileTint(
                fill = Hsl.color(h, s, l, if (dark) 0.16f else 0.11f),
                edge = Hsl.color(h, s, l, if (dark) 0.38f else 0.30f),
                ink = Hsl.color(h, inkS, if (dark) 0.78 else inkLight, 1f),
            )
        }
    }
}

/** A file chip's colours for `path`, in the look in use. */
@Composable
fun fileTint(path: String): FileTint {
    val c = Trek.colors
    return remember(path, c.dark, c.text) { FileTint.of(path, c.dark, c.text) }
}

object Hsl {
    /** Hue (0…1), saturation and lightness of an `0xRRGGBB` colour. */
    fun from(rgb: Int): Triple<Double, Double, Double> {
        val r = ((rgb shr 16) and 0xFF) / 255.0
        val g = ((rgb shr 8) and 0xFF) / 255.0
        val b = (rgb and 0xFF) / 255.0
        val mx = maxOf(r, g, b)
        val mn = minOf(r, g, b)
        val l = (mx + mn) / 2
        if (mx == mn) return Triple(0.0, 0.0, l)
        val d = mx - mn
        val s = if (l > 0.5) d / (2 - mx - mn) else d / (mx + mn)
        var h = when (mx) {
            r -> (g - b) / d + (if (g < b) 6 else 0)
            g -> (b - r) / d + 2
            else -> (r - g) / d + 4
        }
        h /= 6
        return Triple(h, s, l)
    }

    /** The colour of hue (0…1), saturation and lightness, as the iPhone's `UIColor(hue:saturation:lightness:)`. */
    fun color(hue: Double, s: Double, l: Double, alpha: Float = 1f): Color {
        val c = (1 - abs(2 * l - 1)) * s
        val x = c * (1 - abs((hue * 6) % 2 - 1))
        val m = l - c / 2
        val (r, g, b) = when ((hue * 6).toInt() % 6) {
            0 -> Triple(c, x, 0.0)
            1 -> Triple(x, c, 0.0)
            2 -> Triple(0.0, c, x)
            3 -> Triple(0.0, x, c)
            4 -> Triple(x, 0.0, c)
            else -> Triple(c, 0.0, x)
        }
        return Color((r + m).toFloat().coerceIn(0f, 1f), (g + m).toFloat().coerceIn(0f, 1f), (b + m).toFloat().coerceIn(0f, 1f), alpha)
    }
}
