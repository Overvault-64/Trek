package dev.trek.mobile.model

import dev.trek.mobile.demo.DemoHost
import dev.trek.mobile.demo.DemoSwitches
import dev.trek.mobile.net.ConnectionState
import java.util.UUID
import kotlinx.serialization.Serializable

/** The newest Trek a computer knows of (the snapshot's `release`). */
@Serializable
data class TrekRelease(
    val version: String = "",
    /** The first line of its release notes. */
    val note: String? = null,
)

/** How an update a computer runs is going (`phone_update`, to every phone). */
data class PhoneUpdate(
    val state: State,
    val version: String? = null,
    /** Why it failed, in the computer's words. */
    val message: String? = null,
) {
    enum class State {
        /** The phone asked; the computer hasn't said it started yet. Never sent by one. */
        ASKING, BUILDING, INSTALLING, INSTALLED, FAILED,
        /** One this app doesn't know, from a newer computer. */
        UNKNOWN;

        companion object {
            fun of(wire: String?): State = entries.firstOrNull { it != ASKING && it.name.equals(wire, ignoreCase = true) } ?: UNKNOWN
        }
    }

    /** What the phone says about it. */
    val text: String get() = when (state) {
        State.ASKING -> "Asking your Mac…"
        State.BUILDING -> "Building on your Mac…"
        State.INSTALLING -> "Installing… Trek will close and open again"
        State.INSTALLED -> "Installed: Trek will restart"
        State.FAILED -> message?.ifEmpty { null } ?: "The update didn't go through."
        State.UNKNOWN -> "Updating…"
    }

    /** Still going: nothing to press but wait. */
    val running: Boolean get() = state == State.ASKING || state == State.BUILDING || state == State.INSTALLING
}

/**
 * A newer Trek on a paired computer than this app, which that computer builds and installs when
 * the phone asks (`update_phone`). What a computer builds then is the iPhone's app: none installs
 * this one yet, so only the demo's offers it, once told to, and nothing is asked of a real one ([offers]).
 */
object AppUpdate {
    data class Available(
        /** The computer's name. */
        val mac: String,
        /** The Trek it offers ("0.4.21"): a release it found, else the one it runs. */
        val version: String,
        val note: String? = null,
        val hostId: String = "",
        /** It builds and installs on request; else it does by itself, in time. */
        val canUpdate: Boolean = false,
    )

    const val FEATURE = "update_phone"

    /** Whether `host` can install this app. */
    fun offers(host: HostUi): Boolean = host.hostId == DemoHost.ID && DemoSwitches.release != null

    /** The newest Trek among the computers this phone is connected to, when it's newer than this app. */
    fun available(hosts: List<HostUi>, app: String): Available? = newest(
        hosts.filter { offers(it) && it.state is ConnectionState.Connected && (it.kind == MachineKind.MAC || it.kind == MachineKind.UNKNOWN) }.mapNotNull { h ->
            offered(h.version, h.release)?.let { Available(h.name, it.version, it.note, h.hostId, FEATURE in h.features) }
        },
        app,
    )

    /**
     * What a computer offers: the release its snapshot names (newer than itself when its updater
     * found one it hasn't installed), else the version it runs, with no note.
     */
    fun offered(running: String?, release: TrekRelease?): TrekRelease? {
        val own = running?.let { TrekRelease(it) }
        if (release == null || release.version.isEmpty()) return own
        return if (own != null && isNewer(own.version, release.version)) own else release
    }

    /** The newest of `offers` that's newer than `app`. */
    fun newest(offers: List<Available>, app: String): Available? =
        offers.filter { isNewer(it.version, app) }.reduceOrNull { best, o -> if (isNewer(o.version, best.version)) o else best }

    /**
     * Versions as Trek numbers them: "0.4.21" is newer than "0.4.20"; a pre-release of a version is
     * newer than the one before it and older than its release. What follows a "+" doesn't count.
     */
    fun isNewer(a: String, than: String): Boolean {
        val (x, pa) = parts(a)
        val (y, pb) = parts(than)
        for (i in 0 until maxOf(x.size, y.size)) {
            val d = x.getOrElse(i) { 0 }.compareTo(y.getOrElse(i) { 0 })
            if (d != 0) return d > 0
        }
        return when {
            pa == null -> pb != null
            pb == null -> false
            else -> numeric(pa, pb) > 0
        }
    }

    private fun parts(v: String): Pair<List<Int>, String?> {
        val pieces = v.trim().trimStart('v').substringBefore('+').split('-', limit = 2)
        return pieces[0].split('.').filter { it.isNotEmpty() }.map { it.toIntOrNull() ?: 0 } to pieces.getOrNull(1)
    }

    /** As people sort: runs of digits by their number, the rest by its letters. */
    private fun numeric(a: String, b: String): Int {
        val run = Regex("\\d+|\\D+")
        val x = run.findAll(a).map { it.value }.toList()
        val y = run.findAll(b).map { it.value }.toList()
        for (i in 0 until minOf(x.size, y.size)) {
            val (p, q) = x[i] to y[i]
            val d = if (p[0].isDigit() && q[0].isDigit()) p.toBigInteger().compareTo(q.toBigInteger()) else p.compareTo(q)
            if (d != 0) return d
        }
        return x.size - y.size
    }

    /**
     * "Later" on an offer: that version stays out of sight until the app is started again or a day
     * has passed, whichever comes first. A newer version is offered at once.
     */
    data class Dismissal(val version: String, val at: Long, /** The run of the app it was dismissed in. */ val launch: String = LAUNCH) {
        fun hides(version: String, now: Long = System.currentTimeMillis(), launch: String = LAUNCH) =
            this.version == version && this.launch == launch && now - at < LASTS

        companion object {
            const val LASTS = 24 * 3_600_000L
            /** This run of the app; a new one each time. */
            val LAUNCH: String = UUID.randomUUID().toString()
        }
    }
}
