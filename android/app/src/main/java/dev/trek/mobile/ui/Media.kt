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
            val s = line.trim()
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

/** Where an answer's pictures come from: the thread's computer, when it sends them (`media`). */
class ThreadMedia(
    val key: String,
    val served: Boolean,
    private val fetch: suspend (path: String, maxPx: Int) -> MediaChunk,
) {
    suspend fun image(path: String, maxPx: Int): ImageBitmap? {
        val k = "$key/$path@$maxPx"
        cache.get(k)?.let { return it }
        if (!served) return null
        val chunk = try { fetch(path, maxPx) } catch (e: RequestFailed) { return null }
        return withContext(Dispatchers.Default) {
            val bytes = runCatching { Base64.decode(chunk.bytes_b64, Base64.DEFAULT) }.getOrNull() ?: return@withContext null
            decode(bytes, maxPx)
        }?.also { cache.put(k, it) }
    }

    fun cached(path: String, maxPx: Int): ImageBitmap? = cache.get("$key/$path@$maxPx") ?: cache.get("web:$path@$maxPx")

    companion object {
        /** The most of a picture on the web to fetch. */
        private const val WEB_MOST = 20L shl 20

        /** Pictures kept a while in memory, by what they weigh. */
        private val cache = object : LruCache<String, ImageBitmap>(24 shl 20) {
            override fun sizeOf(key: String, value: ImageBitmap) = value.width * value.height * 4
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

        /** A picture on the web, from there, scaled to fit `maxPx` a side. */
        suspend fun web(url: String, maxPx: Int): ImageBitmap? {
            val k = "web:$url@$maxPx"
            cache.get(k)?.let { return it }
            return withContext(Dispatchers.IO) {
                runCatching {
                    val conn = URL(url).openConnection() as HttpURLConnection
                    conn.connectTimeout = 15_000
                    conn.readTimeout = 30_000
                    try {
                        if (conn.responseCode !in 200..299 || conn.contentLengthLong > WEB_MOST) return@runCatching null
                        val bytes = conn.inputStream.use { it.readNBytes(WEB_MOST.toInt() + 1) }
                        if (bytes.size > WEB_MOST) return@runCatching null
                        decode(bytes, maxPx)
                    } finally {
                        conn.disconnect()
                    }
                }.getOrNull()
            }?.also { cache.put(k, it) }
        }

        /** The pictures a thread names, from its computer when it sends them. */
        fun of(model: AppModel, hostId: String, threadId: String, features: List<String>) =
            ThreadMedia("$hostId:$threadId", FEATURE_MEDIA in features) { path, px ->
                model.ask(hostId, MediaRequest(threadId, path, maxPx = px, long = "top")).read()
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
    var open by remember { mutableStateOf<ImageBitmap?>(null) }
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        for (p in pictures) AnswerImage(p) { open = it }
    }
    open?.let { PictureViewer(it) { open = null } }
}

/** Sharp across a phone's width. */
private const val THUMB_PX = 1024

/** One picture of an answer, in its own proportions, no taller than 360. */
@Composable
private fun AnswerImage(picture: MediaLink, onOpen: (ImageBitmap) -> Unit) {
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
    Crossfade(loaded, label = "picture") { image ->
        if (image != null) {
            val shape = RoundedCornerShape(12.dp)
            BoxWithConstraints(Modifier.fillMaxWidth()) {
                val density = LocalDensity.current
                val w = with(density) { image.width.toDp() }
                val h = with(density) { image.height.toDp() }
                val k = min(maxWidth / w, 360.dp / h)
                Image(
                    image, null, contentScale = ContentScale.Crop, alignment = Alignment.TopCenter,
                    modifier = Modifier.size(w * k, h * k).clip(shape).border(0.5.dp, c.border, shape)
                        .clickable(role = Role.Button) { onOpen(image) }
                        .clearAndSetSemantics { contentDescription = picture.label; role = Role.Button },
                )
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

/** A picture full screen, on black; a tap anywhere closes it. */
@Composable
private fun PictureViewer(image: ImageBitmap, onClose: () -> Unit) {
    Dialog(onDismissRequest = onClose, properties = DialogProperties(usePlatformDefaultWidth = false)) {
        Box(
            Modifier.fillMaxSize().background(Color.Black).clickable(role = Role.Button, onClickLabel = "Close", onClick = onClose),
            contentAlignment = Alignment.Center,
        ) {
            Image(image, null, contentScale = ContentScale.Fit, modifier = Modifier.fillMaxSize())
        }
    }
}
