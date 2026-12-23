package dev.trek.mobile.model

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.util.Base64
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.IconReply
import java.io.File
import java.util.concurrent.ConcurrentHashMap
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.withContext

/** Icons as a computer draws them (a service's logo, a bot's picture): asked for once, kept by hash. */
class IconStore(private val folder: File?) {
    /** `template`: a shape to tint. */
    class Icon(val image: Bitmap, val template: Boolean)

    private val images = ConcurrentHashMap<String, Icon>()
    private val loading = ConcurrentHashMap<String, Deferred<Icon?>>()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)

    /** What's in memory already, to draw at once. */
    fun cached(hash: String?): Icon? = hash?.let { images[it] }

    /** What this phone has already, in memory or on disk: nothing is asked. */
    suspend fun kept(hash: String): Icon? = images[hash]
        ?: if (!hash.matches(NAME)) null else withContext(Dispatchers.IO) { read(hash) }?.also { images[hash] = it }

    /** The icon `hash`: from memory, from disk, else from the computer through `ask`. */
    suspend fun icon(hash: String, ask: suspend () -> IconReply): Icon? {
        images[hash]?.let { return it }
        // It names a file: a computer's hash is letters and digits.
        if (!hash.matches(NAME)) return null
        // In the store's own scope: the row that asked first may go before it comes.
        return loading.computeIfAbsent(hash) {
            scope.async {
                try {
                    (read(hash) ?: fetch(hash, ask))?.also { images[hash] = it }
                } finally {
                    loading.remove(hash)
                }
            }
        }.await()
    }

    private companion object { val NAME = Regex("[A-Za-z0-9_-]{1,128}") }

    private fun read(hash: String): Icon? {
        val dir = folder ?: return null
        for ((file, template) in listOf(File(dir, "$hash.png") to false, File(dir, "$hash-t.png") to true)) {
            if (file.exists()) BitmapFactory.decodeFile(file.path)?.let { return Icon(it, template) }
        }
        return null
    }

    private suspend fun fetch(hash: String, ask: suspend () -> IconReply): Icon? {
        val reply = try { ask() } catch (e: RequestFailed) { return null }
        return withContext(Dispatchers.IO) {
            val bytes = runCatching { Base64.decode(reply.png, Base64.DEFAULT) }.getOrNull() ?: return@withContext null
            val image = BitmapFactory.decodeByteArray(bytes, 0, bytes.size) ?: return@withContext null
            val template = reply.template ?: false
            folder?.let { dir -> runCatching { dir.mkdirs(); File(dir, if (template) "$hash-t.png" else "$hash.png").writeBytes(bytes) } }
            Icon(image, template)
        }
    }
}
