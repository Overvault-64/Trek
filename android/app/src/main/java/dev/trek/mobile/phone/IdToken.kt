package dev.trek.mobile.phone

import java.math.BigInteger
import java.security.KeyFactory
import java.security.Signature
import java.security.spec.RSAPublicKeySpec
import java.util.Base64
import kotlinx.serialization.json.JsonObject

/**
 * An OpenID Connect ID token, read only after its signature was checked against the issuer's
 * published keys (RS256, the one algorithm OpenAI's discovery document names).
 */
data class IdToken(val subject: String, val email: String?, val name: String?) {
    class Refused(val why: String) : Exception(why)

    companion object {
        /** How far this phone's clock may be off, in seconds. */
        const val LEEWAY = 60

        /** Checks `token` whole: signature, issuer, audience, expiry, nonce and a subject. `now` in milliseconds. */
        fun verify(token: String, keys: String, issuer: String, audience: String, nonce: String, now: Long = System.currentTimeMillis()): IdToken {
            val parts = token.split('.')
            if (parts.size != 3) throw Refused("not a token")
            val header = read(parts[0]) ?: throw Refused("not a token")
            val claims = read(parts[1]) ?: throw Refused("not a token")
            val signature = data(parts[2]) ?: throw Refused("not a token")
            if (header.text("alg") != "RS256") throw Refused("algorithm")
            val kid = header.text("kid")
            // The key the token names; without a name, any of the issuer's RSA keys.
            val candidates = parseObject(keys)?.objects("keys").orEmpty().filter { it.text("kty") == "RSA" && (kid == null || it.text("kid") == kid) }
            val signed = "${parts[0]}.${parts[1]}".toByteArray()
            if (candidates.none { signs(it, signed, signature) }) throw Refused(if (candidates.isEmpty()) "unknown key" else "signature")

            if (claims.text("iss") != issuer) throw Refused("issuer")
            val audiences = claims.texts("aud") ?: listOfNotNull(claims.text("aud"))
            if (audience !in audiences) throw Refused("audience")
            // Several audiences: the token names the one it was made for.
            if ((audiences.size > 1 || "azp" in claims) && claims.text("azp") != audience) throw Refused("audience")
            val seconds = now / 1000.0
            if ((claims.number("exp") ?: 0.0) + LEEWAY <= seconds) throw Refused("expired")
            claims.number("iat")?.let { if (it - LEEWAY > seconds) throw Refused("not yet valid") }
            if (claims.text("nonce") != nonce) throw Refused("nonce")
            val sub = claims.text("sub")
            if (sub.isNullOrEmpty()) throw Refused("subject")
            return IdToken(sub, claims.text("email"), claims.text("name"))
        }

        private fun signs(key: JsonObject, signed: ByteArray, signature: ByteArray): Boolean = runCatching {
            val n = BigInteger(1, data(key.text("n")!!)!!)
            val public = KeyFactory.getInstance("RSA").generatePublic(RSAPublicKeySpec(n, BigInteger(1, data(key.text("e")!!)!!)))
            // 2048 bits at least: anything shorter isn't a key to trust.
            n.bitLength() > 2040 && Signature.getInstance("SHA256withRSA").run { initVerify(public); update(signed); verify(signature) }
        }.getOrDefault(false)

        private fun read(part: String): JsonObject? = data(part)?.let { parseObject(it.decodeToString()) }

        /** base64url, padded or not. */
        private fun data(s: String): ByteArray? = runCatching { Base64.getUrlDecoder().decode(s.trimEnd('=')) }.getOrNull()
    }
}
