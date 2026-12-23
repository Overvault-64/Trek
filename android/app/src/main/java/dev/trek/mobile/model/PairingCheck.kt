package dev.trek.mobile.model

import dev.trek.mobile.net.CertificatePin
import dev.trek.mobile.net.PairingLink
import dev.trek.mobile.net.Transport
import dev.trek.mobile.proto.HostInfo
import dev.trek.mobile.store.Pairing

/** What a finished pairing comes to before it's kept (tested apart from sockets). */
object PairingCheck {
    sealed interface Verdict {
        data object Keep : Verdict
        /** The computer that answered isn't the one the code named: nothing is kept. */
        data class Refuse(val text: String) : Verdict
        /** A computer this phone knows, now with another certificate: kept only if the user says so. */
        data class Ask(val before: Pairing) : Verdict
    }

    fun judge(link: PairingLink, host: HostInfo, transport: Transport, known: Pairing?): Verdict {
        val named = link.hostId
        if (!named.isNullOrEmpty() && named != host.id) {
            return Verdict.Refuse("The computer that answered isn't the one this code came from. Nothing was saved.")
        }
        if (known != null && !sameIdentity(known.transport, transport)) return Verdict.Ask(known)
        return Verdict.Keep
    }

    /** The same certificate as before (or both unencrypted, where there's none to compare). */
    fun sameIdentity(before: Transport, now: Transport): Boolean = when {
        before is Transport.Tls && now is Transport.Tls -> when (val pin = now.pin) {
            is CertificatePin.Full -> before.pin.matches(pin.fingerprint)
            is CertificatePin.Prefix -> before.pin == pin
        }
        else -> before == now
    }
}
