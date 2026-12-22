package dev.trek.mobile.phone

import dev.trek.mobile.proto.wireJson
import dev.trek.mobile.store.Sealer
import java.io.File
import java.io.FileOutputStream
import kotlinx.serialization.encodeToString

/**
 * The phone's own secrets, the counterpart of the iPhone's Keychain items: keys for providers, and
 * the records of sign-ins. One file, sealed with a key that never leaves the Android Keystore, in
 * the folder Android leaves out of backups.
 */
class SealedBox(private val file: File, private val sealer: Sealer) {
    private var held: Map<String, String>? = null
    /** The file is there and can't be opened: set aside before anything is written over it. */
    private var unreadable = false

    @Synchronized
    private fun load(): Map<String, String> {
        held?.let { return it }
        if (!file.exists()) return emptyMap<String, String>().also { held = it }
        // The Keystore can stumble: a moment later it opens.
        for (attempt in 0 until 3) {
            runCatching { wireJson.decodeFromString<Map<String, String>>(sealer.open(file.readBytes()).decodeToString()) }
                .onSuccess { held = it; unreadable = false; return it }
            if (attempt < 2) Thread.sleep(50L * (attempt + 1))
        }
        unreadable = true
        return emptyMap()
    }

    fun read(name: String): String? = load()[name]

    fun names(prefix: String): List<String> = load().keys.filter { it.startsWith(prefix) }.sorted()

    /** Keeps `value` under `name` (null: takes it away). False when it couldn't, and what was there stays. */
    @Synchronized
    fun write(name: String, value: String?): Boolean {
        val now = load()
        if (value == null && name !in now) return !unreadable
        val next = if (value == null) now - name else now + (name to value)
        return runCatching {
            val tmp = File(file.parentFile, file.name + ".tmp")
            FileOutputStream(tmp).use { out ->
                out.write(sealer.seal(wireJson.encodeToString(next).encodeToByteArray()))
                out.fd.sync()
            }
            if (unreadable) file.renameTo(File(file.parentFile, file.name + ".unreadable"))
            check(tmp.renameTo(file))
            unreadable = false
            held = next
        }.isSuccess
    }

    fun remove(name: String): Boolean = write(name, null)

    internal inline fun <reified T> readAs(name: String): T? = read(name)?.let { runCatching { wireJson.decodeFromString<T>(it) }.getOrNull() }
    internal inline fun <reified T> writeAs(name: String, value: T): Boolean = write(name, wireJson.encodeToString(value))
}

/** The user's keys for the providers this phone calls itself. They stay on it: never sent to a paired computer, to Trek, or into a log. */
class PhoneKeys(private val box: SealedBox, private val changed: (String) -> Unit) {
    fun key(provider: String): String? = box.read(PREFIX + provider)?.ifEmpty { null }
    fun has(provider: String): Boolean = key(provider) != null

    /** Saves `key` (trimmed), replacing any; an empty one removes it. False when the phone didn't take it. */
    fun save(key: String, provider: String): Boolean {
        val done = box.write(PREFIX + provider, key.trim().ifEmpty { null })
        if (done) changed(provider)
        return done
    }

    fun remove(provider: String): Boolean = save("", provider)

    private companion object { const val PREFIX = "key:" }
}
