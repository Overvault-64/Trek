package dev.trek.mobile.net

import java.security.SecureRandom
import java.security.cert.CertificateException
import java.security.cert.X509Certificate
import java.util.concurrent.TimeUnit
import javax.net.ssl.SSLContext
import javax.net.ssl.X509TrustManager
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
    fun url(address: String, encrypted: Boolean): String? {
        val a = address.trim()
        if (a.isEmpty() || a.contains('/') || a.contains('%')) return null
        val withBrackets = if (a.count { it == ':' } > 1 && !a.startsWith("[")) {
            // A bare IPv6 address with no port; the Mac always names one, so leave it out.
            return null
        } else a
        // Unencrypted only on this network or a tailnet.
        if (!encrypted && !isLocal(a)) return null
        return (if (encrypted) "wss://" else "ws://") + withBrackets + "/"
    }

    /** A tailnet address: 100.64.0.0/10, or a MagicDNS `*.ts.net` name. */
    fun isTailnet(address: String): Boolean {
        val host = host(address)
        if (host.endsWith(".ts.net")) return true
        val parts = host.split('.').mapNotNull { it.toIntOrNull() }
        return parts.size == 4 && parts[0] == 100 && parts[1] in 64..127
    }

    /**
     * An address plain `ws://` may go to: a private, link-local or loopback IP, a tailnet one, a
     * `.local` or MagicDNS name, or a single-label name the network resolves. Never a host out on
     * the internet: unencrypted, a token there could be read on the way.
     */
    fun isLocal(address: String): Boolean {
        val host = host(address).lowercase().trimEnd('.')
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
        // A bare name ("studio-mac"): resolved on this network, not on the internet.
        // A bare name on this network ("studio"): letters in it, as a number alone ("134744072")
        // can be an internet address written as one.
        return !host.contains('.') && host.any { it.isLetter() } && host.all { it.isLetterOrDigit() || it == '-' }
    }

    fun host(address: String): String {
        val a = address.trim()
        if (a.startsWith("[")) return a.substring(1, a.indexOf(']').takeIf { it > 0 } ?: a.length)
        val colon = a.lastIndexOf(':')
        return if (colon > 0) a.substring(0, colon) else a
    }
}
