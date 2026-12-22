package dev.trek.mobile.model

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.ImageDecoder
import android.media.MediaMetadataRetriever
import android.net.Uri
import android.provider.OpenableColumns
import android.util.Base64
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import dev.trek.mobile.proto.ImageUpload
import dev.trek.mobile.proto.Uploads
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.RandomAccessFile
import java.util.UUID
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/**
 * A photo picked to go with a message: shown as a tile, sent as a JPEG small enough for the wire
 * (the long side at most 1600 pixels, under about 900 KB), as Trek on iPhone sends it.
 */
class PickedPhoto(val image: Bitmap, val id: String = UUID.randomUUID().toString()) {
    /** The photo as it goes to the computer. */
    fun upload(): ImageUpload? {
        val longest = maxOf(image.width, image.height).coerceAtLeast(1)
        val scale = minOf(1f, Uploads.PHOTO_SIDE.toFloat() / longest)
        val sized = if (scale < 1f) {
            Bitmap.createScaledBitmap(image, (image.width * scale).toInt().coerceAtLeast(1), (image.height * scale).toInt().coerceAtLeast(1), true)
        } else image
        var quality = 82
        var data = jpeg(sized, quality)
        while (data.size > Uploads.PHOTO_BYTES && quality > 35) {
            quality -= 12
            data = jpeg(sized, quality)
        }
        if (data.isEmpty()) return null
        return ImageUpload("image/jpeg", Base64.encodeToString(data, Base64.NO_WRAP))
    }

    private fun jpeg(b: Bitmap, quality: Int): ByteArray =
        ByteArrayOutputStream().also { b.compress(Bitmap.CompressFormat.JPEG, quality, it) }.toByteArray()
}

/**
 * A video or file picked to go with a message (`uploads`): a copy in the app's cache (what the
 * picker hands over may not stay readable), sent to the computer a piece at a time when the
 * message goes.
 */
data class PickedFile(
    val file: File,
    val name: String,
    val size: Long,
    val video: Boolean,
    /** A video's length in seconds, and a frame of it. */
    val duration: Double? = null,
    val thumbnail: Bitmap? = null,
    /** It's on a computer already: which one, and under what upload id. */
    val sent: Pair<String, String>? = null,
    /** How much of it is up (0…1) while it's being sent. */
    val progress: Double? = null,
    val id: String = UUID.randomUUID().toString(),
) {
    /** Takes the copy here away (it was sent, or taken off the message). */
    fun discard() {
        file.parentFile?.deleteRecursively()
    }

    /** `length` bytes from `offset`, as base64. */
    fun piece(offset: Long, length: Int): String {
        val bytes = ByteArray(length)
        RandomAccessFile(file, "r").use { f ->
            f.seek(offset)
            f.readFully(bytes)
        }
        return Base64.encodeToString(bytes, Base64.NO_WRAP)
    }
}

/** What a thread's composer holds besides its words: photos, videos and files, and whether they're going up. */
class ComposerAttachments {
    val photos = mutableStateListOf<PickedPhoto>()
    val files = mutableStateListOf<PickedFile>()
    /** Its files are going up: the message waits, as it is, until they're in. */
    var uploading by mutableStateOf(false)

    val isEmpty: Boolean get() = photos.isEmpty() && files.isEmpty()

    /** Changes the file `id`, if it's still here. */
    fun change(id: String, f: (PickedFile) -> PickedFile) {
        val i = files.indexOfFirst { it.id == id }
        if (i >= 0) files[i] = f(files[i])
    }

    fun clear() {
        photos.clear()
        files.forEach { it.discard() }
        files.clear()
    }
}

/** Reading what the pickers hand back. Each says what it couldn't read in `failed`. */
object Picking {
    /** Where the copies are kept. */
    fun copies(context: Context) = File(context.cacheDir, "Attachments")

    /** Photos and videos from the photo picker: photos as pictures, videos copied with a length and a frame. */
    suspend fun media(context: Context, uris: List<Uri>, failed: (String) -> Unit): Pair<List<PickedPhoto>, List<PickedFile>> =
        withContext(Dispatchers.IO) {
            val photos = mutableListOf<PickedPhoto>()
            val videos = mutableListOf<PickedFile>()
            var lostVideo = false
            for (uri in uris) {
                val type = context.contentResolver.getType(uri).orEmpty()
                if (type.startsWith("video/")) {
                    val (name, size) = describe(context, uri)
                    val refused = Uploads.tooBig(name, size)
                    if (refused != null) {
                        failed(refused)
                        continue
                    }
                    val copied = runCatching { copy(context, uri, false, name) }.getOrNull()
                    if (copied == null) lostVideo = true else videos.add(copied)
                } else {
                    val image = runCatching { picture(context, uri) }.getOrNull()
                    if (image != null) photos.add(PickedPhoto(image)) else failed("That photo couldn't be read")
                }
            }
            if (lostVideo) failed("A video couldn't be read from the photo library")
            photos to videos
        }

    /** Files from the document picker, copied here; one too big for the computer is said, not taken. */
    suspend fun files(context: Context, uris: List<Uri>, failed: (String) -> Unit): List<PickedFile> = withContext(Dispatchers.IO) {
        uris.mapNotNull { uri ->
            val (name, size) = describe(context, uri)
            Uploads.tooBig(name, size)?.let { failed(it); return@mapNotNull null }
            val video = context.contentResolver.getType(uri).orEmpty().startsWith("video/")
            runCatching { copy(context, uri, video, name) }.getOrElse {
                failed("Couldn't read $name")
                null
            }
        }
    }

    /**
     * Where picks are read and copied: the app's, not the screen's, so a pick finishes, and lands in
     * its thread's composer, even if the screen went meanwhile.
     */
    val scope = kotlinx.coroutines.CoroutineScope(kotlinx.coroutines.SupervisorJob() + Dispatchers.Main.immediate)

    /** Empties the copies (at launch: no composer holds one then). */
    fun clearCopies(context: Context) {
        copies(context).deleteRecursively()
    }

    private fun describe(context: Context, uri: Uri): Pair<String, Long> {
        var name = uri.lastPathSegment?.substringAfterLast('/') ?: "file"
        var size = -1L
        context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE), null, null, null)?.use { c ->
            if (c.moveToFirst()) {
                c.getColumnIndex(OpenableColumns.DISPLAY_NAME).takeIf { it >= 0 && !c.isNull(it) }?.let { name = c.getString(it) }
                c.getColumnIndex(OpenableColumns.SIZE).takeIf { it >= 0 && !c.isNull(it) }?.let { size = c.getLong(it) }
            }
        }
        return name to size
    }

    /** A copy of `uri` in a folder of its own, so two files of one name both keep it. */
    private fun copy(context: Context, uri: Uri, video: Boolean, named: String? = null): PickedFile {
        val name = (named ?: describe(context, uri).first).replace('/', '-').ifEmpty { "file" }
        val dir = File(copies(context), UUID.randomUUID().toString()).apply { mkdirs() }
        val dest = File(dir, name)
        try {
            context.contentResolver.openInputStream(uri)!!.use { input ->
                dest.outputStream().use { out ->
                    val buffer = ByteArray(64 shl 10)
                    var total = 0L
                    while (true) {
                        val n = input.read(buffer)
                        if (n < 0) break
                        total += n
                        // Stop copying past what the computer takes.
                        Uploads.tooBig(name, total)?.let { throw IllegalStateException(it) }
                        out.write(buffer, 0, n)
                    }
                }
            }
        } catch (e: Exception) {
            dir.deleteRecursively()
            throw e
        }
        var file = PickedFile(dest, name, dest.length(), video)
        if (video) file = look(file)
        return file
    }

    /** A video's length, and a frame from its start a tile's size. */
    private fun look(f: PickedFile): PickedFile = runCatching {
        val r = MediaMetadataRetriever()
        try {
            r.setDataSource(f.file.path)
            val ms = r.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION)?.toLongOrNull()
            val frame = r.getScaledFrameAtTime(100_000, MediaMetadataRetriever.OPTION_CLOSEST_SYNC, 240, 240)
            f.copy(duration = ms?.let { it / 1000.0 }, thumbnail = frame)
        } finally {
            r.release()
        }
    }.getOrDefault(f)

    /** A photo, at most twice the sent size along its long side (a camera's is 48 MB whole). */
    private fun picture(context: Context, uri: Uri): Bitmap {
        val source = ImageDecoder.createSource(context.contentResolver, uri)
        return ImageDecoder.decodeBitmap(source) { decoder, info, _ ->
            val longest = maxOf(info.size.width, info.size.height)
            val most = Uploads.PHOTO_SIDE * 2
            if (longest > most) {
                val s = most.toFloat() / longest
                decoder.setTargetSize((info.size.width * s).toInt().coerceAtLeast(1), (info.size.height * s).toInt().coerceAtLeast(1))
            }
            decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
        }
    }

    /** A picture from the computer's base64, or null. */
    fun decode(base64: String): Bitmap? = runCatching {
        val bytes = Base64.decode(base64, Base64.DEFAULT)
        BitmapFactory.decodeByteArray(bytes, 0, bytes.size)
    }.getOrNull()
}
