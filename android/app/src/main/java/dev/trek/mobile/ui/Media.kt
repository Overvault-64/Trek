package dev.trek.mobile.ui

import android.graphics.BitmapFactory
import android.util.Base64
import android.util.LruCache
import androidx.compose.animation.Crossfade
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import dev.trek.mobile.R
import dev.trek.mobile.model.AppModel
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.FEATURE_MEDIA
import dev.trek.mobile.proto.MediaChunk
import dev.trek.mobile.proto.MediaRequest
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import java.net.HttpURLConnection
import java.net.URI
import java.net.URL
import java.net.URLDecoder
import kotlin.math.min
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** Links to a local path with spaces in it, which agents write bare (`![shot](/Users/a/My Shots/x.png)`)
 *  though CommonMark wants `<…>` around them: written so the link patterns read them, as the
 *  iPhone does. Destinations in backtick code are left as they are. */
object LenientLinks {
    fun normalize(text: String): String {
        if ("](" !in text) return text
        val out = StringBuilder()
        var rest = 0
        var ticks = 0
        while (true) {
            val at = text.indexOf("](", rest)
            if (at < 0) break
            val end = at + 2
            ticks += text.substring(rest, end).count { it == '`' }
            out.append(text, rest, end)
            rest = end
            if (ticks % 2 != 0) continue
            val (lead, dest) = destination(text, rest) ?: continue
            out.append(lead).append('<').append(dest).append('>')
            rest += lead.length + dest.length
        }
        return out.append(text.substring(rest)).toString()
    }

    /** After a link's `](` at `from`: the whitespace before its destination and the destination,
     *  when that is a local path with whitespace in it. */
    private fun destination(text: String, from: Int): Pair<String, String>? {
        var start = from
        while (start < text.length && (text[start] == ' ' || text[start] == '\t')) start++
        val lead = text.substring(from, start)
        if (!isLocalPath(text, start)) return null
        var depth = 0
        var close = -1
        var i = start
        while (i < text.length) {
            val c = text[i]
            if (c == '\n' || c == '\r') return null
            if (c == '\\') {
                i++
                if (i == text.length) break
            } else if (c == '(') {
                depth++
            } else if (c == ')') {
                if (depth == 0) { close = i; break }
                depth--
            }
            i++
        }
        if (close < 0) return null
        var inner = text.substring(start, close).trimEnd(' ', '\t')
        val quote = inner.lastOrNull()
        if (quote == '"' || quote == '\'') {
            val open = inner.dropLast(1).lastIndexOf(quote)
            if (open > 0 && (inner[open - 1] == ' ' || inner[open - 1] == '\t')) inner = inner.substring(0, open)
        }
        inner = inner.trimEnd(' ', '\t')
        if (inner.none { it == ' ' || it == '\t' } || '<' in inner || '>' in inner) return null
        return lead to inner
    }

    private fun isLocalPath(text: String, at: Int): Boolean {
        val s = text.substring(at)
        if (s.startsWith("/")) return !s.startsWith("//")
        if (s.startsWith("~/") || s.startsWith("file://")) return true
        return s.length >= 3 && s[0].isLetter() && s[0].code < 128 && s[1] == ':' && (s[2] == '\\' || s[2] == '/')
    }
}

/** An image or video link in an answer: `![alt](link)` or `[name](link)`. */
data class MediaLink(val name: String, val link: String) {
    /** The link without a `file://` or a `#fragment`/`?query`, as the computer resolves it. */
    val path: String
        get() {
            var p = link.removePrefix("file://")
            if (web == null) p.indexOfFirst { it == '#' || it == '?' }.takeIf { it >= 0 }?.let { p = p.substring(0, it) }
            return runCatching { URLDecoder.decode(p.replace("+", "%2B"), "UTF-8") }.getOrDefault(p)
        }

    val web: String? get() = link.takeIf { it.startsWith("https://") || it.startsWith("http://") }

    val ext: String
        get() {
            val p = web?.let { runCatching { URI(it).path }.getOrNull() } ?: path
            return p.substringAfterLast('/').substringAfterLast('.', "").lowercase()
        }

    val label: String
        get() = name.trim().ifEmpty { (web?.let { runCatching { URI(it).path }.getOrNull() } ?: path).substringAfterLast('/') }

    companion object {
        private val image = Regex("""!\[([^\]\n]*)\]\(\s*(?:<([^>\n]+)>|([^)\s]+))(?:\s+"[^"\n]*")?\s*\)""")
        val imageExtensions = setOf("png", "jpg", "jpeg", "gif", "webp", "heic", "heif", "tiff", "tif", "bmp")

        /** The pictures on a line that's nothing but pictures, else null. */
        fun images(line: String): List<MediaLink>? {
            val s = LenientLinks.normalize(line.trim())
            val found = mutableListOf<MediaLink>()
            val rest = StringBuilder()
            var at = 0
            for (m in image.findAll(s)) {
                rest.append(s, at, m.range.first)
                found.add(MediaLink(m.groupValues[1], m.groups[2]?.value ?: m.groups[3]?.value.orEmpty()))
                at = m.range.last + 1
            }
            rest.append(s.substring(at))
            if (found.isEmpty() || rest.isNotBlank()) return null
            // Only links that are pictures: a local file by its extension, or anything on the web.
            return found.takeIf { all -> all.all { it.web != null || it.ext in imageExtensions } }
        }
    }
}

/** A picture as it came: `cut` when the computer sent only the top of a long one. */
class ShownPicture(val image: ImageBitmap, val cut: Boolean = false) {
    /** Too tall to read whole at an answer's height: a page's full-length screenshot. */
    val long: Boolean get() = cut || LongPicture.isLong(image.width, image.height)
}

/** A picture far taller than it's wide, as the iPhone and the Mac tell one (`long_picture.rs`). */
object LongPicture {
    /** This many times as tall as it's wide: more than any phone's screen. */
    const val RATIO = 2.6f
    /** One with fewer pixels across isn't blown up to the column's width. */
    const val NARROWEST = 240

    fun isLong(width: Int, height: Int) = width >= NARROWEST && height > width * RATIO
}

/** Where an answer's pictures come from: the thread's computer, when it sends them (`media`). */
class ThreadMedia(
    val key: String,
    val served: Boolean,
    private val fetch: suspend (path: String, maxPx: Int, long: String) -> MediaChunk,
) {
    /** A picture fitting `maxPx` a side; of a long one, `long` says which part: "top" or "whole". */
    suspend fun image(path: String, maxPx: Int, long: String = "top"): ShownPicture? {
        val k = "$key/$path@$maxPx/$long"
        cache.get(k)?.let { return it }
        if (!served) return null
        val chunk = try { fetch(path, maxPx, long) } catch (e: RequestFailed) { return null }
        return withContext(Dispatchers.Default) {
            val bytes = runCatching { Base64.decode(chunk.bytes_b64, Base64.DEFAULT) }.getOrNull() ?: return@withContext null
            decode(bytes, maxPx)?.let { ShownPicture(it, chunk.cut == true) }
        }?.also { cache.put(k, it) }
    }

    fun cached(path: String, maxPx: Int): ShownPicture? = cache.get("$key/$path@$maxPx/top") ?: cache.get("web:$path@$maxPx")

    companion object {
        /** The most of a picture on the web to fetch. */
        private const val WEB_MOST = 20 shl 20

        /** Pictures kept a while in memory, by what they weigh. */
        private val cache = object : LruCache<String, ShownPicture>(24 shl 20) {
            override fun sizeOf(key: String, value: ShownPicture) = value.image.width * value.image.height * 4
        }

        /** `bytes` as a picture no more than about `maxPx` a side. */
        private fun decode(bytes: ByteArray, maxPx: Int): ImageBitmap? {
            val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
            BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
            var sample = 1
            while (maxOf(bounds.outWidth, bounds.outHeight) / (sample * 2) >= maxPx) sample *= 2
            val opts = BitmapFactory.Options().apply { inSampleSize = sample }
            return BitmapFactory.decodeByteArray(bytes, 0, bytes.size, opts)?.asImageBitmap()
        }

        /** Up to `most` bytes of a stream, or null when there are more. */
        private fun readAtMost(input: java.io.InputStream, most: Int): ByteArray? {
            val out = java.io.ByteArrayOutputStream()
            val buffer = ByteArray(64 shl 10)
            while (true) {
                val n = input.read(buffer)
                if (n < 0) return out.toByteArray()
                out.write(buffer, 0, n)
                if (out.size() > most) return null
            }
        }

        /** A picture on the web, from there, scaled to fit `maxPx` a side. */
        suspend fun web(url: String, maxPx: Int): ShownPicture? {
            val k = "web:$url@$maxPx"
            cache.get(k)?.let { return it }
            return withContext(Dispatchers.IO) {
                runCatching {
                    val conn = URL(url).openConnection() as HttpURLConnection
                    conn.connectTimeout = 15_000
                    conn.readTimeout = 30_000
                    try {
                        if (conn.responseCode !in 200..299 || conn.contentLengthLong > WEB_MOST) return@runCatching null
                        val bytes = conn.inputStream.use { readAtMost(it, WEB_MOST) } ?: return@runCatching null
                        decode(bytes, maxPx)?.let { ShownPicture(it) }
                    } finally {
                        conn.disconnect()
                    }
                }.getOrNull()
            }?.also { cache.put(k, it) }
        }

        /** The pictures a thread names, from its computer when it sends them. */
        fun of(model: AppModel, hostId: String, threadId: String, features: List<String>) =
            ThreadMedia("$hostId:$threadId", FEATURE_MEDIA in features) { path, px, long ->
                model.ask(hostId, MediaRequest(threadId, path, maxPx = px, long = long)).read()
            }
    }
}

/** The thread whose answers are being drawn, for their pictures. */
val LocalThreadMedia = staticCompositionLocalOf<ThreadMedia?> { null }

@Composable
fun ProvideThreadMedia(media: ThreadMedia?, content: @Composable () -> Unit) =
    CompositionLocalProvider(LocalThreadMedia provides media, content = content)

/** The pictures an answer shows on a line of their own; a tap opens one full screen. */
@Composable
fun AnswerImages(pictures: List<MediaLink>) {
    var open by remember { mutableStateOf<Pair<MediaLink, ShownPicture>?>(null) }
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        for (p in pictures) AnswerImage(p) { open = p to it }
    }
    open?.let { (link, shown) -> PictureViewer(link, shown) { open = null } }
}

/** Sharp across a phone's width. */
private const val THUMB_PX = 1024

/** What the viewer asks for: as sharp as a phone's screen. */
private const val VIEW_PX = 2048

/** One picture of an answer, in its own proportions, no taller than 360; of a long one its top,
 *  fading out where it's cut. */
@Composable
private fun AnswerImage(picture: MediaLink, onOpen: (ShownPicture) -> Unit) {
    val c = Trek.colors
    val media = LocalThreadMedia.current
    val path = picture.web ?: picture.path
    var loaded by remember(path) { mutableStateOf(media?.cached(path, THUMB_PX)) }
    var failed by remember(path) { mutableStateOf(false) }
    // A picture on the web comes from there; a file from the computer, when it sends them.
    val reachable = picture.web != null || media?.served == true
    LaunchedEffect(path, media) {
        if (loaded != null || !reachable) return@LaunchedEffect
        val got = if (picture.web != null) ThreadMedia.web(path, THUMB_PX) else media?.image(path, THUMB_PX)
        loaded = got
        failed = got == null
    }
    Crossfade(loaded, label = "picture") { shown ->
        if (shown != null) {
            val image = shown.image
            val long = shown.long
            val shape = RoundedCornerShape(12.dp)
            BoxWithConstraints(Modifier.fillMaxWidth()) {
                val density = LocalDensity.current
                val w = with(density) { image.width.toDp() }
                val h = with(density) { image.height.toDp() }
                // A long one's top: as wide as it may be, never taller than that.
                val (bw, bh) = if (long) {
                    val bw = minOf(maxWidth, w)
                    bw to minOf(bw, 360.dp)
                } else {
                    val k = min(maxWidth / w, 360.dp / h)
                    w * k to h * k
                }
                Box(
                    Modifier.size(bw, bh).clip(shape).border(0.5.dp, c.border, shape)
                        .clickable(role = Role.Button) { onOpen(shown) }
                        .clearAndSetSemantics {
                            contentDescription = if (long) "${picture.label}, the top of a long picture" else picture.label
                            role = Role.Button
                        },
                    contentAlignment = Alignment.BottomCenter,
                ) {
                    Image(
                        image, null, contentScale = ContentScale.Crop, alignment = Alignment.TopCenter,
                        modifier = Modifier.fillMaxSize().then(if (long) Modifier.fadesOut() else Modifier),
                    )
                    if (long) SeeAll()
                }
            }
        } else {
            MediaPlaceholder(
                if (failed) R.drawable.ic_photo_badge_exclamationmark else R.drawable.ic_photo,
                when {
                    failed -> "Couldn't load ${picture.label}"
                    reachable -> null
                    else -> "${picture.label} · on your computer"
                },
            )
        }
    }
}

/** Solid down to 72% of the height, then fading to 12% at the foot. */
private fun Modifier.fadesOut() = graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }
    .drawWithContent {
        drawContent()
        drawRect(
            Brush.verticalGradient(0.72f to Color.Black, 1f to Color.Black.copy(alpha = 0.12f)),
            blendMode = BlendMode.DstIn,
        )
    }

/** There's more than shows. */
@Composable
private fun SeeAll() {
    val c = Trek.colors
    Row(
        Modifier.padding(bottom = 12.dp).clip(CircleShape).background(c.surface).border(0.5.dp, c.border, CircleShape)
            .padding(horizontal = 12.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        Icon(painterResource(R.drawable.ic_arrow_down), null, tint = c.text, modifier = Modifier.size(sym(11f)))
        Text("See all", style = TrekType.footnote.copy(fontWeight = FontWeight.Medium), color = c.text)
    }
}

/** Where a picture will be: a spinner while it comes, or a line saying why it won't. */
@Composable
fun MediaPlaceholder(icon: Int, text: String?, height: androidx.compose.ui.unit.Dp = 140.dp) {
    val c = Trek.colors
    Column(
        Modifier.fillMaxWidth().height(height).clip(RoundedCornerShape(12.dp)).background(c.text.copy(alpha = 0.05f)).padding(horizontal = 12.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp, Alignment.CenterVertically), horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        if (text != null) {
            Icon(painterResource(icon), null, tint = c.muted, modifier = Modifier.size(sym(20f, if (icon == R.drawable.ic_photo) 1.2f else 1.42f)))
            Text(text, style = TrekType.footnote, color = c.muted, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
        } else {
            CircularProgressIndicator(Modifier.size(18.dp), color = c.muted, strokeWidth = 2.dp)
        }
    }
}

/** A picture full screen, on black, all of it: a long one as wide as the screen, scrolling. A tap
 *  anywhere closes it. It shows what the answer had until the sharper, whole picture comes. */
@Composable
private fun PictureViewer(link: MediaLink, shown: ShownPicture, onClose: () -> Unit) {
    val media = LocalThreadMedia.current
    var image by remember(link) { mutableStateOf(shown.image) }
    var long by remember(link) { mutableStateOf(shown.long) }
    LaunchedEffect(link, media) {
        val whole = if (link.web != null) ThreadMedia.web(link.web!!, VIEW_PX) else media?.image(link.path, VIEW_PX, long = "whole")
        if (whole != null) {
            image = whole.image
            long = whole.long
        }
    }
    Dialog(onDismissRequest = onClose, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Box(
            Modifier.fillMaxSize().background(Color.Black).clickable(role = Role.Button, onClickLabel = "Close", onClick = onClose)
                .semantics { contentDescription = link.label },
            contentAlignment = Alignment.Center,
        ) {
            if (long) {
                Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState())) {
                    Image(
                        image, null, contentScale = ContentScale.FillWidth,
                        modifier = Modifier.fillMaxWidth().aspectRatio(image.width.toFloat() / image.height),
                    )
                }
            } else {
                Image(image, null, contentScale = ContentScale.Fit, modifier = Modifier.fillMaxSize())
            }
        }
    }
}
