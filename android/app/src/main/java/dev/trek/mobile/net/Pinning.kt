package dev.trek.mobile.net

import java.security.SecureRandom
import java.security.cert.CertificateException
import java.security.cert.X509Certificate
import java.util.concurrent.TimeUnit
import javax.net.ssl.SSLContext
import javax.net.ssl.X509TrustManager
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.OkHttpClient

/**
 * Checks the Mac's certificate against the pin during the TLS handshake. The certificate is
 * self-signed, so its fingerprint is the whole of the trust decision: the first certificate of the
 * chain, SHA-256 of its DER, compared with the pin. Anything else fails the handshake. It runs
 * before any byte of ours goes out, so a wrong server never sees the pairing code or the token.
 */
class PinningTrustManager(private val pin: CertificatePin) : X509TrustManager {
    /** The fingerprint of the last certificate accepted. */
    @Volatile var seen: String? = null
        private set

    /** The fingerprint of a certificate refused for not matching the pin ("" when none came). */
    @Volatile var rejected: String? = null
        private set

    override fun checkServerTrusted(chain: Array<out X509Certificate>?, authType: String?) {
        val leaf = chain?.firstOrNull()
        if (leaf == null) {
            rejected = ""
            throw CertificateException("No certificate")
        }
        val fp = Fingerprint.of(leaf.encoded)
        if (pin.matches(fp)) {
            seen = fp
            rejected = null
            return
        }
        rejected = fp
        throw CertificateException("Not the paired computer")
    }

    override fun checkClientTrusted(chain: Array<out X509Certificate>?, authType: String?) {
        throw CertificateException("No client certificates")
    }

    override fun getAcceptedIssuers(): Array<X509Certificate> = emptyArray()
}

object PinnedClient {
    /**
     * A client for one dial. Each gets an SSL context of its own, so no TLS session is resumed
     * across pins (a resumed session would skip the check). The host name isn't checked: the pin
     * decides, and the Mac is reached by address.
     */
    fun build(base: OkHttpClient, transport: Transport, connectTimeoutMs: Long = 8_000): Pair<OkHttpClient, PinningTrustManager?> {
        val builder = base.newBuilder()
            .connectTimeout(connectTimeoutMs, TimeUnit.MILLISECONDS)
            .readTimeout(0, TimeUnit.MILLISECONDS)
            .pingInterval(0, TimeUnit.MILLISECONDS)
            .retryOnConnectionFailure(false)
        return when (transport) {
            is Transport.Plain -> builder.build() to null
            is Transport.Tls -> {
                val tm = PinningTrustManager(transport.pin)
                val ctx = SSLContext.getInstance("TLS")
                ctx.init(null, arrayOf(tm), SecureRandom())
                builder
                    .sslSocketFactory(ctx.socketFactory, tm)
                    .hostnameVerifier { _, _ -> true }
                    .build() to tm
            }
        }
    }
}

/** Where a Mac's address leads: `wss://192.168.1.20:7420/`, `wss://[fe80::1]:7420/`. */
object Address {
    /**
     * `host:port` read the way OkHttp will dial it, so every check below looks at the host the
     * socket really goes to. Null for anything but a plain host and port: a user name, a path, a
     * query, a fragment, a backslash, a zone (`%`), or a port out of range.
     */
    fun parse(address: String, encrypted: Boolean = true): HttpUrl? {
        val a = address.trim()
        if (a.isEmpty() || a.any { it.isWhitespace() || it in "/\\@?#%" }) return null
        // A bare IPv6 address with no port; the Mac always names one, so leave it out.
        if (a.count { it == ':' } > 1 && !a.startsWith("[")) return null
        val url = ((if (encrypted) "https://" else "http://") + a + "/").toHttpUrlOrNull() ?: return null
        if (url.username.isNotEmpty() || url.password.isNotEmpty() || url.query != null || url.fragment != null) return null
        if (url.encodedPath != "/") return null
        return url
    }

    fun url(address: String, encrypted: Boolean): String? {
        val u = parse(address, encrypted) ?: return null
        // Unencrypted only on this network or a tailnet.
        if (!encrypted && !isLocalHost(u.host)) return null
        val host = if (u.host.contains(':')) "[${u.host}]" else u.host
        return (if (encrypted) "wss://" else "ws://") + host + ":" + u.port + "/"
    }

    /** A tailnet address: 100.64.0.0/10, or a MagicDNS `*.ts.net` name. */
    fun isTailnet(address: String): Boolean {
        val host = host(address).lowercase().trimEnd('.')
        if (host.endsWith(".ts.net")) return true
        val parts = host.split('.').mapNotNull { it.toIntOrNull() }
        return parts.size == 4 && parts[0] == 100 && parts[1] in 64..127
    }

    /**
     * An address plain `ws://` may go to: a private, link-local or loopback IP, a tailnet one, a
     * `.local` or MagicDNS name, or a single-label name the network resolves. Never a host out on
     * the internet: unencrypted, a token there could be read on the way. An address that doesn't
     * parse as a plain host and port is never local.
     */
    fun isLocal(address: String): Boolean = parse(address)?.let { isLocalHost(it.host) } ?: false

    private fun isLocalHost(raw: String): Boolean {
        val host = raw.lowercase().trimEnd('.')
        if (host.isEmpty()) return false
        if (host.endsWith(".local") || host.endsWith(".ts.net") || host == "localhost") return true
        val v4 = host.split('.')
        if (v4.size == 4 && v4.all { p -> p.toIntOrNull()?.let { it in 0..255 } == true }) {
            val (a, b) = v4[0].toInt() to v4[1].toInt()
            return a == 10 || a == 127 || (a == 172 && b in 16..31) || (a == 192 && b == 168) ||
                (a == 169 && b == 254) || (a == 100 && b in 64..127)
        }
        if (host.contains(':')) {
            val first = host.substringBefore(':').ifEmpty { "0" }.toIntOrNull(16) ?: return false
            return host == "::1" || (first and 0xffc0) == 0xfe80 || (first and 0xfe00) == 0xfc00
        }
        // A bare name on this network ("studio"): letters in it, as a number alone ("134744072")
        // can be an internet address written as one.
        return !host.contains('.') && host.any { it.isLetter() } && host.all { it.isLetterOrDigit() || it == '-' }
    }

    /** The host part, as dialled; for words on screen, the text before the port when it doesn't parse. */
    fun host(address: String): String {
        parse(address)?.let { return it.host }
        val a = address.trim()
        if (a.startsWith("[")) return a.substring(1, a.indexOf(']').takeIf { it > 0 } ?: a.length)
        val colon = a.lastIndexOf(':')
        return if (colon > 0) a.substring(0, colon) else a
    }
}
