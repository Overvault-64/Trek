package dev.trek.mobile.net

/**
 * A `trek://pair?host=…&code=…&name=…&hid=…&fp=…&alt=…` link from the Mac's QR code. A link
 * never pairs by itself: it only opens the "Pair with <name>?" confirmation.
 */
data class PairingLink(
    val address: String,
    val code: String,
    val name: String? = null,
    val hostId: String? = null,
    /** The full certificate fingerprint; null for a Mac that doesn't serve TLS (plain `ws://`). */
    val fingerprint: String?,
    /** The Mac's other addresses (`alt`): its tailnet one beside its Wi-Fi one. */
    val alternates: List<String> = emptyList(),
) {
    val transport: Transport
        get() = fingerprint?.let { Transport.Tls(CertificatePin.Full(it)) } ?: Transport.Plain

    companion object {
        /**
         * Null for anything that isn't a well-formed pairing link, including one whose `fp` is
         * present but not a SHA-256 (rather than quietly treating it as a plain-`ws://` Mac).
         */
        fun parse(string: String): PairingLink? {
            val text = string.trim()
            val schemeEnd = text.indexOf(':')
            if (schemeEnd <= 0 || text.substring(0, schemeEnd) != "trek") return null
            val rest = text.substring(schemeEnd + 1).removePrefix("//")
            val q = rest.indexOf('?')
            val path = if (q >= 0) rest.substring(0, q) else rest
            if (path != "pair" && !path.startsWith("pair/") && !path.contains("pair")) return null
            val query = if (q >= 0) parseQuery(rest.substring(q + 1)) else emptyMap()
            val host = query["host"]?.takeIf { it.isNotEmpty() } ?: return null
            val code = query["code"]?.takeIf { it.isNotEmpty() } ?: return null
            val fp = query["fp"]?.let { Fingerprint.full(it) ?: return null }
            val alts = (query["alt"] ?: "").split(',').map { it.trim() }.filter { it.isNotEmpty() && it != host }
            return PairingLink(
                address = host,
                code = code,
                name = query["name"]?.takeIf { it.isNotEmpty() },
                hostId = query["hid"]?.takeIf { it.isNotEmpty() },
                fingerprint = fp,
                alternates = alts,
            )
        }

        /** The first value of each name, percent-decoded. A `+` stays a `+`, as the iPhone's `URLComponents` reads it. */
        private fun parseQuery(q: String): Map<String, String> {
            val out = LinkedHashMap<String, String>()
            for (part in q.split('&')) {
                if (part.isEmpty()) continue
                val eq = part.indexOf('=')
                val name = decode(if (eq >= 0) part.substring(0, eq) else part)
                val value = if (eq >= 0) decode(part.substring(eq + 1)) else ""
                out.putIfAbsent(name, value)
            }
            return out
        }

        private fun decode(s: String): String {
            val bytes = java.io.ByteArrayOutputStream()
            var i = 0
            while (i < s.length) {
                val c = s[i]
                if (c == '%' && i + 2 < s.length) {
                    val hex = s.substring(i + 1, i + 3).toIntOrNull(16)
                    if (hex != null) {
                        bytes.write(hex)
                        i += 3
                        continue
                    }
                }
                bytes.write(c.toString().toByteArray(Charsets.UTF_8))
                i++
            }
            return bytes.toString(Charsets.UTF_8.name())
        }
    }
}
