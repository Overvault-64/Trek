package dev.trek.mobile.phone

import java.io.IOException
import java.net.InetAddress
import java.net.URI
import java.net.UnknownHostException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import okhttp3.Call
import okhttp3.Callback
import okhttp3.Dns
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.Response
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException

/** What a tool said: words for the model (an error is words too, which it reads and carries on). */
data class ToolAnswer(val output: String, val failed: Boolean)

/**
 * The tools a thread on this phone can call (docs/PHONE_STANDALONE.md, "Tools without a shell").
 * Nothing here runs code: a tool reads something and answers in text.
 */
class PhoneTools(http: OkHttpClient, private val dns: Dns = Dns.SYSTEM, private val deadlineMs: Long = DEADLINE_MS) {
    /**
     * Names are looked up here and nowhere else, and one that points inside is refused: what's
     * connected to is what was checked, however often a name's answer changes.
     */
    private val guarded = object : Dns {
        override fun lookup(hostname: String) = dns.lookup(hostname).onEach { if (isPrivate(it)) throw Inside(hostname, it.hostAddress.orEmpty()) }
    }
    private val http = http.newBuilder().dns(guarded).proxy(java.net.Proxy.NO_PROXY).followRedirects(false).followSslRedirects(false)
        .cache(null).cookieJar(okhttp3.CookieJar.NO_COOKIES).build()

    /** Runs `call`. `limit` caps the answer in characters. */
    suspend fun run(call: PhoneToolCall, limit: Int): ToolAnswer = when (call.name) {
        WEB_FETCH.name -> call.input.text("url")?.ifEmpty { null }?.let { fetch(it, limit) } ?: ToolAnswer("web_fetch needs a url.", true)
        else -> ToolAnswer("There is no tool called ${call.name}. The tools are: ${ALL.joinToString(", ") { it.name }}.", true)
    }

    suspend fun fetch(raw: String, limit: Int): ToolAnswer =
        withTimeoutOrNull(deadlineMs) { read(raw, limit) } ?: ToolAnswer("$raw took longer than ${deadlineMs / 1000} seconds; not read.", true)

    private suspend fun read(raw: String, limit: Int): ToolAnswer {
        val url = raw.trim().toHttpUrlOrNull()
            ?: return ToolAnswer("That isn't a web address web_fetch can read: give a full http:// or https:// URL.", true)
        try {
            var at: HttpUrl = url
            // Each redirect is checked the same way before it's followed.
            repeat(MAX_HOPS) { hop ->
                val moved = "The page redirected somewhere web_fetch won't go: "
                if (isPrivate(at.host)) {
                    val why = "${at.host} is on a private or local network; web_fetch reads public pages only."
                    return ToolAnswer(if (hop == 0) why else "$moved$why Not read.", true)
                }
                val page = try { get(at) } catch (e: Inside) {
                    return ToolAnswer(if (hop == 0) e.words else "$moved${e.words} Not read.", true)
                }
                val to = page.location ?: return answer(url, page, limit)
                at = at.resolve(to) ?: return ToolAnswer("$moved$to isn't a web page. Not read.", true)
            }
            return ToolAnswer("$url couldn't be read: it redirected too many times.", true)
        } catch (e: CancellationException) {
            throw e
        } catch (e: IOException) {
            return ToolAnswer("$url couldn't be read: ${e.words()}", true)
        }
    }

    private suspend fun answer(url: HttpUrl, page: Page, limit: Int): ToolAnswer = withContext(Dispatchers.Default) {
        val type = page.type
        if (type.isNotEmpty() && listOf("text", "json", "xml", "javascript").none { it in type }) {
            return@withContext ToolAnswer("$url is $type, not text; web_fetch reads text and web pages.", true)
        }
        var text = if ("html" in type || "<html" in page.body.take(512).lowercase()) text(page.body) else page.body
        if (text.length > limit) text = text.take(limit) + "\n\n[cut at $limit characters]"
        if (page.status >= 400) ToolAnswer("$url answered ${page.status}.\n\n${text.take(2000)}", true)
        else ToolAnswer(text.ifEmpty { "(the page has no text)" }, false)
    }

    private class Page(val status: Int, val type: String, val location: String?, val body: String)

    /** Reads a page, off the caller's thread; stopped with whoever waits for it, however steadily it still arrives. */
    private suspend fun get(url: HttpUrl): Page = suspendCancellableCoroutine { c ->
        val call = http.newCall(
            Request.Builder().url(url).header("User-Agent", "Mozilla/5.0 (Android) Trek")
                .header("Accept", "text/html, text/plain, application/json, text/markdown;q=0.9, */*;q=0.5").build(),
        )
        c.invokeOnCancellation { call.cancel() }
        call.enqueue(object : Callback {
            override fun onFailure(call: Call, e: IOException) = c.resumeWithException(e)
            override fun onResponse(call: Call, response: Response) {
                val page = runCatching {
                    response.use { r ->
                        val to = r.header("Location")?.takeIf { r.code in REDIRECTS }
                        val s = r.body?.source()
                        if (to == null) s?.request(MAX_BYTES)
                        val body = if (to != null || s == null) "" else s.buffer.snapshot(minOf(s.buffer.size, MAX_BYTES).toInt()).utf8()
                        Page(r.code, r.header("Content-Type").orEmpty().lowercase(), to, body)
                    }
                }
                page.onSuccess { c.resume(it) }.onFailure { c.resumeWithException(it as? IOException ?: IOException(it)) }
            }
        })
    }

    private class Inside(host: String, address: String) : UnknownHostException(host) {
        val words = "$host points to $address, on a private or local network; web_fetch reads public pages only."
    }

    companion object {
        val WEB_FETCH = PhoneToolSpec(
            "web_fetch",
            "Fetch a public web page (http or https) and return its text. Use it to read a link the user gave or to check something current. Pages on private or local networks can't be fetched.",
            """{"type":"object","properties":{"url":{"type":"string","description":"The page's full URL, starting with https:// or http://"}},"required":["url"]}""",
        )
        /** Every tool a phone thread has. */
        val ALL = listOf(WEB_FETCH)

        const val MAX_BYTES = 3_000_000L
        /** The longest a page may take, start to end, however steadily it arrives. */
        const val DEADLINE_MS = 30_000L
        private const val MAX_HOPS = 10
        private val REDIRECTS = listOf(301, 302, 303, 307, 308)

        /** What a tool row shows for a call: its kind, title and detail. */
        fun title(call: PhoneToolCall): Triple<String, String, String> {
            if (call.name != WEB_FETCH.name) return Triple("other", call.name, call.arguments)
            val url = call.input.text("url").orEmpty()
            return Triple("web", "Read ${runCatching { URI(url).host }.getOrNull() ?: "a page"}", url)
        }

        /**
         * Whether `text` has a link `web_fetch` could read: an http(s) address, or a public site
         * written plainly (`www.example.com`, `example.com/about`). Not a file's name (`README.md`), an
         * email address, or a machine on the user's own network.
         */
        fun hasLink(text: String): Boolean {
            // A pasted log can be megabytes; a link worth reading is near its start.
            val near = text.take(20_000)
            if ('.' !in near) return false
            return near.split(Regex("\\s+")).any { w ->
                val word = w.lowercase()
                for (scheme in listOf("http://", "https://")) if (scheme in word) return@any isPublicSite(word.substringAfter(scheme))
                if ('@' in word || "://" in word) return@any false
                val plain = word.dropWhile { !it.isLetterOrDigit() }
                if (!isPublicSite(plain)) return@any false
                val host = plain.takeWhile { it.isLetterOrDigit() || it == '.' || it == '-' }
                val ending = host.split('.').lastOrNull { it.isNotEmpty() }
                host.startsWith("www.") || ending in listOf("com", "org", "net", "edu", "gov")
            }
        }

        /** `address` (after any `https://`) begins with the name of a site on the public internet. */
        private fun isPublicSite(address: String): Boolean {
            val host = address.takeWhile { it !in "/?#:)>]\"'`,;" }.trim('.', '*', '_', '!')
            val labels = host.split('.')
            return labels.size > 1 && labels.all { it.isNotEmpty() } && !isPrivate(host)
        }

        private fun isPrivate(a: InetAddress): Boolean =
            a.isLoopbackAddress || a.isAnyLocalAddress || a.isLinkLocalAddress || a.isSiteLocalAddress || isPrivate(a.hostAddress.orEmpty())

        /**
         * A host that names this phone, the local network or a private range: never fetched, so a model
         * can't be steered into reading the user's router or another app's local server.
         */
        fun isPrivate(host: String): Boolean {
            val h = host.lowercase().removeSuffix(".").removeSurrounding("[", "]")
            if (h == "localhost" || listOf(".localhost", ".local", ".internal", ".lan", ".home.arpa").any(h::endsWith) || ('.' !in h && ':' !in h)) return true
            if (':' in h) {
                // A zone (`fe80::1%en0`) names a local link.
                return '%' in h || h == "::1" || h == "::" || listOf("fe80", "fc", "fd", "::ffff:").any(h::startsWith)
            }
            val parts = h.split('.')
            // A number written another way (`127.1`, `010.0.0.1`): some systems read it as an address of this network.
            val number = parts.all { p -> p.isNotEmpty() && (p.all(Char::isDigit) || p.startsWith("0x")) }
            if (number && (parts.size != 4 || parts.any { it.length > 1 && it.startsWith("0") })) return true
            val v4 = parts.mapNotNull { it.toIntOrNull()?.takeIf { n -> n in 0..255 } }
            if (parts.size != 4 || v4.size != 4) return false
            return when (v4[0]) {
                0, 10, 127 -> true
                169 -> v4[1] == 254
                192 -> v4[1] == 168
                100 -> v4[1] in 64..127
                172 -> v4[1] in 16..31
                else -> false
            }
        }

        private val HIDDEN = listOf("script", "style", "noscript", "svg", "head", "template").map { Regex("(?i)<$it\\b[^>]*>[\\s\\S]*?</$it>") }
        private val COMMENTS = Regex("<!--[\\s\\S]*?-->")
        private val BREAKS = Regex("(?i)<(br|/p|/div|/li|/h[1-6]|/tr|/section|/article)\\b[^>]*>")
        private val ITEMS = Regex("(?i)<li\\b[^>]*>")
        private val TAGS = Regex("<[^>]+>")
        private val ENTITIES = listOf(
            "&nbsp;" to " ", "&lt;" to "<", "&gt;" to ">", "&quot;" to "\"", "&#39;" to "'", "&apos;" to "'", "&mdash;" to "—", "&ndash;" to "–",
            "&hellip;" to "…", "&rsquo;" to "’", "&lsquo;" to "‘", "&ldquo;" to "“", "&rdquo;" to "”", "&amp;" to "&",
        )

        /** A page's readable text: scripts, styles and tags gone, entities decoded, blank runs closed up. */
        fun text(html: String): String {
            var s = HIDDEN.fold(html) { t, r -> r.replace(t, " ") }
            s = COMMENTS.replace(s, " ")
            s = BREAKS.replace(s, "\n")
            s = ITEMS.replace(s, "\n- ")
            s = TAGS.replace(s, " ")
            for ((k, v) in ENTITIES) s = s.replace(k, v)
            s = s.replace(Regex("[ \\t\\u00a0]+"), " ")
            return s.replace(Regex(" *\\n[ \\n]*"), "\n").trim()
        }
    }
}
