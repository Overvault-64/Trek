package dev.trek.mobile.ui

import android.graphics.Bitmap
import android.media.MediaMetadataRetriever
import android.net.Uri
import android.text.format.Formatter
import android.util.Base64
import android.widget.MediaController
import android.widget.VideoView
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import dev.trek.mobile.R
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.MediaRequest
import dev.trek.mobile.ui.theme.Trek
import dev.trek.mobile.ui.theme.TrekType
import java.io.File
import java.io.RandomAccessFile
import java.security.MessageDigest
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.withContext

/** What came of fetching a file a thread names. */
sealed interface FileOutcome {
    data class Here(val file: File) : FileOutcome
    /** Bigger than the most that's fetched without asking (`total` bytes): fetched on a tap. */
    data class Large(val total: Long) : FileOutcome
    /** The computer couldn't send it (its message), or the connection went. */
    data class Failed(val why: String) : FileOutcome
    /** Not here, and the computer doesn't send files (an older Trek, or none connected). */
    data object OnComputer : FileOutcome
}

/**
 * Files a thread names (a video in an answer), from its computer a piece at a time (`media` with
 * `length`), kept in the app's cache. One download per file at a time: a second card showing the
 * same file waits on the first. What a stopped download got is kept, and a tap carries on from it.
 */
object ThreadFiles {
    /** The most one piece carries (`trek_remote::MAX_NOTE_FILE_CHUNK`). */
    const val PIECE = 1 shl 20

    /** Fetched without a tap (a video's poster) up to this size. */
    const val AUTO_LIMIT = 24L shl 20

    /** The most the cache keeps of whole files; the oldest go first. */
    private const val KEEP = 300L shl 20

    /** Files coming in now: how much of each is here (0…1). */
    val progress = mutableStateMapOf<String, Float>()

    /** The length the computer said each file is, for a card to show before it's here. */
    val sizes = mutableStateMapOf<String, Long>()

    /** Downloads outlive the card that started them: scrolled away and back, it shows how far
     *  they've got, as the iPhone's do. */
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)

    /** Downloads running now, by file (touched on the main thread only). */
    private val running = HashMap<String, Deferred<FileOutcome>>()

    private fun dir(cache: File) = File(cache, "thread-files").apply { mkdirs() }

    /** The file's name in the cache: its thread and path hashed, its extension kept for players. */
    private fun name(key: String, path: String): String {
        val hash = MessageDigest.getInstance("SHA-256").digest(key.toByteArray()).take(12).joinToString("") { "%02x".format(it) }
        val ext = path.substringAfterLast('/').substringAfterLast('.', "").lowercase().filter { it.isLetterOrDigit() }.take(8)
        return if (ext.isEmpty()) hash else "$hash.$ext"
    }

    fun key(media: ThreadMedia, path: String) = "${media.key}/$path"

    /** The file, if it's here already: no computer needed. */
    fun cached(cache: File, media: ThreadMedia, path: String): File? =
        File(dir(cache), name(key(media, path), path)).takeIf { it.isFile }

    /** `path` from the cache, else from the thread's computer. With `upTo`, a file the computer says
     *  is bigger stops after its first piece. */
    suspend fun fetch(cache: File, media: ThreadMedia, path: String, upTo: Long? = null): FileOutcome =
        withContext(Dispatchers.Main.immediate) {
            val key = key(media, path)
            val final = File(dir(cache), name(key, path))
            if (final.isFile) return@withContext FileOutcome.Here(final)
            running[key]?.let { task ->
                val got = task.await()
                // One that stopped at the size limit doesn't answer a fetch that has none.
                return@withContext if (got is FileOutcome.Large && upTo == null) fetch(cache, media, path) else got
            }
            if (!media.served) return@withContext FileOutcome.OnComputer
            val task = scope.async {
                try {
                    download(media, path, key, final, upTo)
                } catch (e: java.io.IOException) {
                    // A full disk, or the cache cleared under it.
                    FileOutcome.Failed("Couldn't keep it on this phone")
                } finally {
                    running.remove(key)
                    progress.remove(key)
                }
            }
            running[key] = task
            task.await()
        }

    private suspend fun download(media: ThreadMedia, path: String, key: String, final: File, upTo: Long?): FileOutcome {
        val part = File(final.path + ".part")
        var restarted = false
        var total: Long? = null
        while (true) {
            val offset = if (part.isFile) part.length() else 0L
            val chunk = try {
                media.ask(MediaRequest(media.threadId, path, offset = offset, length = PIECE))
            } catch (e: RequestFailed) {
                if (e.code == "bad_request" && offset > 0 && !restarted) {
                    // What a stopped download left is longer than the file is now: start again, once.
                    restarted = true
                    total = null
                    part.delete()
                    continue
                }
                return FileOutcome.Failed(e.message ?: "The computer couldn't send it")
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                return FileOutcome.Failed("The computer couldn't send it")
            }
            val bytes = withContext(Dispatchers.Default) { runCatching { Base64.decode(chunk.bytes_b64, Base64.DEFAULT) }.getOrNull() }
            // The file changed on the computer since part of it came, or a piece doesn't fit: all of it again, once.
            val fits = bytes != null && chunk.offset == offset && (total == null || total == chunk.total) &&
                offset + bytes.size <= chunk.total && (bytes.isNotEmpty() || offset == chunk.total)
            if (!fits) {
                if (restarted) return FileOutcome.Failed("That file didn't come through whole")
                restarted = true
                total = null
                part.delete()
                continue
            }
            total = chunk.total
            sizes[key] = chunk.total
            withContext(Dispatchers.IO) { RandomAccessFile(part, "rw").use { it.seek(offset); it.write(bytes!!) } }
            val have = offset + bytes!!.size
            if (have >= chunk.total) {
                withContext(Dispatchers.IO) {
                    part.renameTo(final)
                    evict(final)
                }
                return FileOutcome.Here(final)
            }
            progress[key] = have.toFloat() / chunk.total
            if (upTo != null && chunk.total > upTo) return FileOutcome.Large(chunk.total)
        }
    }

    /** The oldest whole files go once the cache holds more than it keeps. */
    private fun evict(keeping: File) {
        val files = keeping.parentFile?.listFiles { f -> !f.name.endsWith(".part") }?.sortedByDescending { it.lastModified() } ?: return
        var held = 0L
        for (f in files) {
            held += f.length()
            if (held > KEEP && f != keeping) f.delete()
        }
    }
}

/** What a video card draws of a file that's here: its first frame and length. */
private class Look(val poster: ImageBitmap?, val detail: String?, val aspect: Float?)

/** "1:24", "1:02:05". */
internal fun videoClock(seconds: Double): String {
    val s = Math.round(seconds).toInt()
    return if (s >= 3600) "%d:%02d:%02d".format(s / 3600, s / 60 % 60, s % 60) else "%d:%02d".format(s / 60, s % 60)
}

private suspend fun lookOf(file: File): Look? = withContext(Dispatchers.IO) {
    runCatching {
        val r = MediaMetadataRetriever()
        try {
            r.setDataSource(file.path)
            val frame = r.getFrameAtTime(100_000, MediaMetadataRetriever.OPTION_CLOSEST_SYNC)?.let { b ->
                val k = minOf(1f, 1024f / maxOf(b.width, b.height))
                if (k < 1f) Bitmap.createScaledBitmap(b, (b.width * k).toInt(), (b.height * k).toInt(), true) else b
            }
            val ms = r.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION)?.toLongOrNull() ?: 0
            Look(
                frame?.asImageBitmap(),
                if (ms > 0) videoClock(ms / 1000.0) else null,
                frame?.let { if (it.height > 0) it.width.toFloat() / it.height else 16f / 9 },
            )
        } finally {
            r.release()
        }
    }.getOrNull()
}

private sealed interface Phase {
    data object Idle : Phase
    data object Loading : Phase
    data object OnComputer : Phase
    data class Large(val total: Long) : Phase
    data class Failed(val why: String) : Phase
}

/** A video an answer links on a line of its own: a file on the computer comes over in pieces
 *  (poster, then it plays here); one on the web plays from there. */
@Composable
fun AnswerVideo(link: MediaLink) {
    var playing by remember { mutableStateOf<Uri?>(null) }
    val web = link.web
    if (web != null) {
        WebVideoCard(link, web) { playing = Uri.parse(web) }
    } else {
        LocalVideoCard(link) { playing = Uri.fromFile(it) }
    }
    playing?.let { VideoPlayer(it, link.label) { playing = null } }
}

@Composable
private fun WebVideoCard(link: MediaLink, url: String, onPlay: () -> Unit) {
    val c = Trek.colors
    val shape = RoundedCornerShape(12.dp)
    val host = runCatching { Uri.parse(url).host }.getOrNull() ?: "Video"
    Row(
        Modifier.fillMaxWidth().clip(shape).background(c.surface).border(0.5.dp, c.border, shape)
            .clickable(role = Role.Button, onClickLabel = "Play it", onClick = onPlay).padding(12.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Icon(painterResource(R.drawable.ic_play_circle_fill), null, tint = c.text.copy(alpha = 0.85f), modifier = Modifier.size(sym(26f)))
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(link.label, style = TrekType.subheadline.copy(fontWeight = FontWeight.Medium), color = c.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(host, style = TrekType.caption, color = c.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

@Composable
internal fun LocalVideoCard(link: MediaLink, onPlay: (File) -> Unit) {
    val c = Trek.colors
    val media = LocalThreadMedia.current
    val cache = LocalContext.current.cacheDir
    val scope = rememberCoroutineScope()
    val path = link.path
    var file by remember(path) { mutableStateOf<File?>(null) }
    var look by remember(path) { mutableStateOf<Look?>(null) }
    var phase by remember(path) { mutableStateOf<Phase>(Phase.Idle) }
    var openWhenHere by remember(path) { mutableStateOf(false) }
    val key = media?.let { ThreadFiles.key(it, path) }
    val progress = if (phase == Phase.Loading) key?.let { ThreadFiles.progress[it] } ?: 0f else null
    val size = file?.length() ?: key?.let { ThreadFiles.sizes[it] }

    suspend fun take(outcome: FileOutcome) {
        when (outcome) {
            is FileOutcome.Here -> {
                look = lookOf(outcome.file)
                file = outcome.file
                phase = Phase.Idle
                if (openWhenHere) {
                    openWhenHere = false
                    onPlay(outcome.file)
                }
            }
            is FileOutcome.Large -> phase = Phase.Large(outcome.total)
            is FileOutcome.Failed -> { phase = Phase.Failed(outcome.why); openWhenHere = false }
            FileOutcome.OnComputer -> { phase = Phase.OnComputer; openWhenHere = false }
        }
    }

    LaunchedEffect(path, media?.key, media?.served) {
        if (media == null) { phase = Phase.OnComputer; return@LaunchedEffect }
        ThreadFiles.cached(cache, media, path)?.let { return@LaunchedEffect take(FileOutcome.Here(it)) }
        if (!media.served) { phase = Phase.OnComputer; return@LaunchedEffect }
        // A poster to show: fetched now when it's not too big.
        phase = Phase.Loading
        take(ThreadFiles.fetch(cache, media, path, upTo = ThreadFiles.AUTO_LIMIT))
    }

    val onComputer = file == null && phase == Phase.OnComputer
    val caption = when (val p = phase) {
        Phase.OnComputer -> if (file == null) "On your computer" else null
        is Phase.Failed -> "Couldn't load it. Tap to try again."
        is Phase.Large -> "Video · ${bytes(p.total)} · Tap to download"
        Phase.Loading -> if (size != null) "Video · ${bytes(size)} · Downloading…" else "Video · Downloading…"
        Phase.Idle -> null
    } ?: listOfNotNull("Video", look?.detail, size?.let { bytes(it) }).joinToString(" · ")
    val failed = phase is Phase.Failed

    fun tap() {
        file?.let { return onPlay(it) }
        if (phase == Phase.Loading || phase == Phase.OnComputer || media == null) return
        openWhenHere = true
        phase = Phase.Loading
        scope.launch { take(ThreadFiles.fetch(cache, media, path)) }
    }

    val shape = RoundedCornerShape(12.dp)
    Column(
        Modifier.fillMaxWidth().testTag("answer-video")
            .clickable(enabled = !onComputer, role = Role.Button, onClickLabel = "Play it") { tap() }
            .clearAndSetSemantics {
                contentDescription = link.label
                stateDescription = caption
                role = Role.Button
                if (!onComputer) onClick("Play it") { tap(); true }
            },
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        val aspect = (look?.aspect ?: (16f / 9)).coerceIn(0.75f, 2.4f)
        Box(
            Modifier.fillMaxWidth().heightIn(max = 300.dp).aspectRatio(aspect, matchHeightConstraintsFirst = false)
                .clip(shape).background(Color.Black).border(0.5.dp, c.border, shape),
            contentAlignment = Alignment.Center,
        ) {
            val poster = look?.poster
            if (poster != null) {
                Image(poster, null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
            } else {
                Box(Modifier.fillMaxSize().background(Brush.verticalGradient(listOf(Color(0xFF26262B), Color(0xFF111113)))))
            }
            when {
                progress != null -> DownloadRing(progress, 44.dp, Color.White)
                !onComputer -> Box(
                    Modifier.size(52.dp).clip(CircleShape).background(Color.Black.copy(alpha = 0.35f))
                        .border(0.5.dp, Color.White.copy(alpha = 0.25f), CircleShape),
                    contentAlignment = Alignment.Center,
                ) { Icon(painterResource(R.drawable.ic_play_fill), null, tint = Color.White, modifier = Modifier.size(sym(20f))) }
                else -> Icon(painterResource(R.drawable.ic_film), null, tint = Color.White.copy(alpha = 0.6f), modifier = Modifier.size(sym(24f)))
            }
        }
        Column(Modifier.padding(horizontal = 2.dp), verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Text(
                link.label, style = TrekType.subheadline.copy(fontWeight = FontWeight.SemiBold),
                color = if (onComputer) c.muted else c.text, maxLines = 2, overflow = TextOverflow.Ellipsis,
            )
            Text(
                caption, style = TrekType.footnote.copy(fontFeatureSettings = TrekType.tabular),
                color = if (failed) c.failed else c.muted, maxLines = 2, overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

@Composable
internal fun bytes(n: Long): String = Formatter.formatShortFileSize(LocalContext.current, n)

/** How much of a file is here: a ring filling clockwise. */
@Composable
internal fun DownloadRing(fraction: Float, size: Dp, on: Color) {
    Canvas(
        Modifier.size(size).semantics {
            contentDescription = "Downloading"
            stateDescription = "${(fraction * 100).toInt()} percent"
        },
    ) {
        val w = 3.dp.toPx()
        val inset = w / 2
        val box = Size(this.size.width - w, this.size.height - w)
        drawArc(on.copy(alpha = 0.2f), 0f, 360f, false, Offset(inset, inset), box, style = Stroke(w))
        drawArc(on, -90f, 360f * fraction.coerceIn(0.03f, 1f), false, Offset(inset, inset), box, style = Stroke(w, cap = StrokeCap.Round))
    }
}

/** A video full screen, on black, playing with the system's controls; × closes it. */
@Composable
internal fun VideoPlayer(uri: Uri, label: String, onClose: () -> Unit) {
    Dialog(onClose, DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
        Box(Modifier.fillMaxSize().background(Color.Black).testTag("video-player"), contentAlignment = Alignment.Center) {
            AndroidView(
                factory = { context ->
                    VideoView(context).apply {
                        val controls = MediaController(context)
                        controls.setAnchorView(this)
                        setMediaController(controls)
                        setVideoURI(uri)
                        setOnPreparedListener { start() }
                        contentDescription = label
                    }
                },
                onRelease = { it.stopPlayback() },
                modifier = Modifier.fillMaxWidth(),
            )
            val source = remember { MutableInteractionSource() }
            Box(
                Modifier.align(Alignment.TopStart).statusBarsPadding().padding(start = 16.dp, top = 8.dp).size(40.dp)
                    .pressable(source, small = true).clip(CircleShape).background(Color(0xFF111113))
                    .border(0.5.dp, Color.White.copy(alpha = 0.12f), CircleShape)
                    .clickable(source, indication = null, role = Role.Button, onClick = onClose)
                    .semantics { contentDescription = "Close" },
                contentAlignment = Alignment.Center,
            ) { Icon(painterResource(R.drawable.ic_xmark), null, tint = Color.White, modifier = Modifier.size(sym(15f))) }
        }
    }
}
