package dev.trek.mobile.phone

import dev.trek.mobile.model.Prefs
import dev.trek.mobile.proto.ModelOption
import dev.trek.mobile.proto.wireJson
import java.io.IOException
import java.net.ConnectException
import java.net.NoRouteToHostException
import java.net.SocketTimeoutException
import java.net.URI
import java.net.UnknownHostException
import java.util.UUID
import javax.net.ssl.SSLException
import kotlinx.serialization.Serializable
import kotlinx.serialization.encodeToString
import okhttp3.OkHttpClient
import okhttp3.Request

/**
 * A server the user added that speaks OpenAI's Chat Completions: Ollama, LM Studio or llama.cpp on
 * their own network or Tailscale, or a company's gateway. Its key, when it has one, is with the
 * phone's other keys, under `keyName`, never in here.
 */
@Serializable
data class CustomServer(
    val name: String,
    /** As [CustomServers.address] gives it: scheme, host, port and path, no trailing slash. */
    val baseURL: String,
    /** Model ids typed by hand, for a server that doesn't list its own. */
    val typed: List<String> = emptyList(),
    val id: String = UUID.randomUUID().toString(),
) {
    val keyName: String get() = CustomServers.PREFIX + id
    val agentKey: String get() = "direct:$keyName"

    /** Its host and port, which a yes to send there is for. */
    val place: String get() = CustomServers.place(baseURL) ?: baseURL
    val isNearby: Boolean get() = CustomServers.host(baseURL)?.let(CustomServers::isLocal) ?: false

    /** The logo of what usually answers at its port. */
    val logo: String?
        get() = when (CustomServers.port(baseURL)) {
            11434 -> "ollama"
            1234 -> "lmstudio"
            else -> null
        }

    val info: PhoneProviderInfo get() = PhoneProviderInfo(keyName, name, baseURL, "optional", "", place, streamUsage = false)
}

class CustomServers(private val prefs: Prefs, private val keys: PhoneKeys, private val lists: PhoneModelLists, private val changed: (String) -> Unit) {
    fun all(): List<CustomServer> =
        prefs.string("servers")?.let { runCatching { wireJson.decodeFromString<List<CustomServer>>(it) }.getOrNull() }.orEmpty()

    fun server(id: String): CustomServer? = all().firstOrNull { it.id == id }
    fun ofAgent(agent: String?): CustomServer? = agent?.takeIf { it.startsWith("direct:$PREFIX") }?.let { server(it.removePrefix("direct:$PREFIX")) }

    /** What its list says, then what was typed and isn't in it. */
    fun models(s: CustomServer): List<ModelOption> {
        val listed = lists.cached(s.keyName)
        return listed + s.typed.filter { t -> listed.none { it.id == t } }.map { ModelOption(it, it) }
    }

    /** Adds it, or replaces the one with its id. */
    @Synchronized
    fun save(s: CustomServer) {
        val list = all()
        // Another address: what the old one listed isn't there.
        if (list.firstOrNull { it.id == s.id }?.let { it.baseURL != s.baseURL } == true) lists.forget(s.keyName)
        store(if (list.any { it.id == s.id }) list.map { if (it.id == s.id) s else it } else list + s)
    }

    /** Gone, with its key and its list. False when the phone kept the key: then it stays. */
    @Synchronized
    fun remove(s: CustomServer): Boolean {
        if (!keys.remove(s.keyName)) return false
        lists.forget(s.keyName)
        store(all().filter { it.id != s.id })
        return true
    }

    private fun store(list: List<CustomServer>) {
        prefs.set("servers", wireJson.encodeToString(list))
        changed(PREFIX)
    }

    class BadAddress(val words: String) : Exception(words)

    companion object {
        const val PREFIX = "custom:"

        /**
         * What the user typed as a base URL: `192.168.1.20:11434` becomes `http://192.168.1.20:11434/v1`,
         * `llm.example.com` becomes `https://llm.example.com/v1`. Plain http is for local addresses
         * only: anywhere else the words would cross the internet for anyone to read.
         */
        fun address(raw: String): String {
            var s = raw.trim()
            if (s.isEmpty()) throw BadAddress("Type the server's address.")
            if (s.any(Char::isWhitespace)) throw BadAddress("An address has no spaces in it.")
            val bare = "://" !in s
            if (bare) s = "http://$s"
            val u = runCatching { URI(s) }.getOrNull()
            var scheme = u?.scheme?.lowercase()
            val host = u?.host?.lowercase()
            if (u == null || scheme == null || host.isNullOrEmpty()) {
                // A scheme that isn't the web's is said as that, whatever follows it.
                throw BadAddress("That isn't an address Trek can read. It looks like http://192.168.1.20:11434 or https://llm.example.com/v1.")
            }
            if (scheme != "http" && scheme != "https") throw BadAddress("The address starts with https://, or http:// for a server on your own network.")
            if (u.rawUserInfo != null) throw BadAddress("Leave the name and password out of the address. A key goes in its own field.")
            if (!isLocal(host)) {
                if (bare) scheme = "https"
                else if (scheme == "http") throw BadAddress("$host isn't on your own network, so it needs https://. Over http:// anyone on the way could read your messages.")
            }
            var path = u.rawPath.orEmpty().trimEnd('/')
            // The whole address of a call, copied from a server's docs.
            for (end in listOf("/chat/completions", "/completions", "/models", "/responses")) path = path.removeSuffix(end)
            val out = "$scheme://$host" + (if (u.port >= 0) ":${u.port}" else "") + path.ifEmpty { "/v1" }
            // Read again by what will call it: both must see the same host.
            val read = runCatching { out.asUrl() }.getOrNull()?.host
            if (read != host.trim('[', ']') && !(":" in host && read != null && isLocal(read) == isLocal(host))) throw BadAddress("That isn't an address Trek can read.")
            return out
        }

        internal fun host(base: String): String? = runCatching { base.asUrl().host }.getOrNull()
        /** Its port, when the address says one. */
        internal fun port(base: String): Int? = runCatching { URI(base).port }.getOrNull()?.takeIf { it >= 0 }

        /** An address's host and port, an IPv6 one in its brackets. */
        fun place(base: String): String? {
            val h = host(base) ?: return null
            return (if (":" in h) "[$h]" else h) + (port(base)?.let { ":$it" } ?: "")
        }

        /** Where an address is: its scheme, host and port. A key given for one goes to no other. */
        fun origin(base: String): String = "${base.substringBefore("://")}://${host(base).orEmpty()}:${port(base) ?: ""}"

        /** What a server is called until the user names it: the app that usually answers at its port, else its host. */
        fun name(base: String): String = when (port(base)) {
            11434 -> "Ollama"
            1234 -> "LM Studio"
            else -> host(base) ?: base
        }

        /** An address of the user's own: this device, the local network, or their tailnet. */
        fun isLocal(host: String): Boolean {
            val h = host.lowercase().trim('[', ']')
            if (h == "localhost" || h == "::1") return true
            if (":" in h) {
                // IPv6: unique local (fc00::/7, Tailscale's among them) and link-local (fe80::/10).
                val first = h.substringBefore(':').toIntOrNull(16) ?: return false
                return first and 0xfe00 == 0xfc00 || first and 0xffc0 == 0xfe80
            }
            val parts = h.split('.')
            fun byte(s: String): Int? = s.toIntOrNull()?.takeIf { it in 0..255 && it.toString() == s }
            // Plain decimals only: a system may read 010.8.8.8 or 0x08080808 as a public address.
            if (parts.all { p -> p.firstOrNull() in '0'..'9' && (p.startsWith("0x") || p.all { it in '0'..'9' }) } &&
                (parts.size != 4 || parts.any { byte(it) == null })) return false
            if (parts.size == 4 && parts.all { byte(it) != null }) {
                val a = byte(parts[0])!!
                val b = byte(parts[1])!!
                return when (a) {
                    10, 127 -> true
                    192 -> b == 168
                    169 -> b == 254
                    172 -> b in 16..31
                    // Tailscale's addresses (100.64.0.0/10).
                    100 -> b in 64..127
                    else -> false
                }
            }
            // Names only a local network or tailnet answers for.
            if (parts.size == 1) return h.isNotEmpty()
            return listOf(".local", ".lan", ".home.arpa", ".internal", ".ts.net").any(h::endsWith)
        }
    }
}

/** What a server said when asked for its list of models: what it has, or what's wrong in words someone can act on. */
sealed interface CustomServerCheck {
    data class Works(val models: List<ModelOption>) : CustomServerCheck
    /** It answers, but lists no models: their ids are typed. */
    data object NoList : CustomServerCheck
    data class Failed(val why: String) : CustomServerCheck

    companion object {
        suspend fun run(baseURL: String, key: String, http: OkHttpClient): CustomServerCheck {
            val host = CustomServers.host(baseURL) ?: return Failed("That isn't an address Trek can read.")
            val place = CustomServers.place(baseURL) ?: host
            val mine = key.trim()
            val request = Request.Builder().url("$baseURL/models").header("Accept", "application/json")
                .apply { if (mine.isNotEmpty()) header("Authorization", "Bearer $mine") }.build()
            val heard = try { http.within(12).ask(request) } catch (e: IOException) { return Failed(words(e, place, host)) }
            return when (heard.status) {
                200 -> {
                    if (parseJson(heard.body).let { it == null || it is kotlinx.serialization.json.JsonPrimitive }) {
                        return Failed("$place answered with a web page, not with models. Check the address: it usually ends in /v1.")
                    }
                    val models = PhoneCatalog.models(heard.body, CustomServers.PREFIX)
                    if (models.isEmpty()) NoList else Works(models)
                }
                401, 403 -> Failed(if (mine.isEmpty()) "$place wants a key. Add the one it was set up with." else "$place refused this key.")
                404, 405, 501 -> NoList
                in 300..399 -> Failed("$place sends this address somewhere else. Use the address it ends up at.")
                in 500..999 -> Failed("$place answered with an error of its own (${heard.status}). Is it still starting up?")
                else -> Failed("$place answered ${heard.status}. Check the address: it usually ends in /v1.")
            }
        }

        fun words(e: IOException, place: String, host: String): String {
            val local = CustomServers.isLocal(host)
            return when {
                e is UnknownHostException ->
                    if (local) "No device called $host was found. Are both on the same Wi-Fi, or both on Tailscale? Its number (like 192.168.1.20) works too."
                    else "There's no server called $host. Check the spelling, and that this ${ThisDevice.NOUN} is online."
                e is NoRouteToHostException || "ENETUNREACH" in e.message.orEmpty() || "EHOSTUNREACH" in e.message.orEmpty() ->
                    if (local) "This ${ThisDevice.NOUN} couldn't get to $place. Check that it's on the same Wi-Fi, or on Tailscale."
                    else "This ${ThisDevice.NOUN} is offline."
                e is SocketTimeoutException || e.message == "timeout" ->
                    if (local) "$place didn't answer. Is that device awake, on the same network, and its firewall letting this ${ThisDevice.NOUN} in?"
                    else "$place didn't answer in time. Try again, or check the address."
                e is ConnectException ->
                    if (local) "$host is there, but nothing answers at $place. Is the server running, and set to answer other devices and not just its own computer?"
                    else "$place didn't take the connection. Check the address and its port."
                e is SSLException ->
                    if (local) "$place doesn't offer a secure connection this ${ThisDevice.NOUN} trusts. On your own network, http:// works too."
                    else "$place's certificate isn't one this ${ThisDevice.NOUN} trusts, so Trek didn't send anything."
                else -> "$place couldn't be reached: ${e.words()}"
            }
        }
    }
}
