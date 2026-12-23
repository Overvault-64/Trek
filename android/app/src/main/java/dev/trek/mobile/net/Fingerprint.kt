package dev.trek.mobile.net

import java.security.MessageDigest
import kotlinx.serialization.Serializable

/** Certificate fingerprints as the Mac writes and shows them (`trek-remote/src/tls.rs`). */
object Fingerprint {
    /** How many hex characters the Mac shows to type. */
    const val TYPED_LENGTH = 16

    /** SHA-256 of a certificate's DER encoding, as 64 lowercase hex characters. */
    fun of(der: ByteArray): String =
        MessageDigest.getInstance("SHA-256").digest(der).joinToString("") { "%02x".format(it) }

    /** `ABCD-1234-EF56-7890`: the first 16 hex characters, uppercased and grouped in fours. */
    fun short(fp: String): String = fp.take(TYPED_LENGTH).uppercase().chunked(4).joinToString("-")

    /** A full fingerprint from a link, or null if it isn't 64 hex characters. */
    fun full(s: String): String? {
        val fp = s.lowercase()
        return if (fp.length == 64 && fp.all { it.isHex() }) fp else null
    }

    /** The short form as typed ("abcd 1234 ef56 7890", "ABCD-1234-…") → 16 lowercase hex, or null. */
    fun typedPrefix(s: String): String? {
        val hex = s.lowercase().filter { !it.isWhitespace() && it != '-' }
        return if (hex.length == TYPED_LENGTH && hex.all { it.isHex() }) hex else null
    }

    private fun Char.isHex() = this in '0'..'9' || this in 'a'..'f'
}

/**
 * What a connection trusts. There's no CA here: the Mac's certificate is self-signed, so its
 * fingerprint is the whole of the trust decision, as on the iPhone.
 */
@Serializable
sealed interface CertificatePin {
    /** The full fingerprint (from the QR code, or seen while pairing). */
    @Serializable
    data class Full(val fingerprint: String) : CertificatePin

    /**
     * The first 16 hex characters the Mac shows beside the code, typed by the user. Only used to
     * pair; the full fingerprint seen then is what's kept. 64 bits: no one makes a certificate to
     * match them while a code lasts.
     */
    @Serializable
    data class Prefix(val prefix: String) : CertificatePin

    fun matches(fingerprint: String): Boolean = when (this) {
        is Full -> this.fingerprint == fingerprint
        is Prefix -> prefix.length == Fingerprint.TYPED_LENGTH && fingerprint.startsWith(prefix)
    }

    /** `ABCD-1234-EF56-7890`, as the Mac shows it. */
    val short: String
        get() = when (this) {
            is Full -> Fingerprint.short(fingerprint)
            is Prefix -> Fingerprint.short(prefix)
        }
}

/**
 * How the phone talks to a Mac: TLS pinned to the certificate it paired with (the default), or
 * plain `ws://` only after the user agreed to it through the "Unencrypted connection" warning.
 */
@Serializable
sealed interface Transport {
    @Serializable
    data class Tls(val pin: CertificatePin) : Transport

    @Serializable
    data object Plain : Transport

    val isEncrypted: Boolean get() = this is Tls
}
