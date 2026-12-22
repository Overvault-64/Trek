package dev.trek.mobile.model

import dev.trek.mobile.net.Address
import dev.trek.mobile.net.CertificatePin
import dev.trek.mobile.net.ConnectionState
import dev.trek.mobile.net.Fingerprint
import dev.trek.mobile.net.PairingLink
import dev.trek.mobile.net.TrekConnection
import dev.trek.mobile.net.Transport
import dev.trek.mobile.proto.AgentOption
import dev.trek.mobile.proto.HostInfo
import dev.trek.mobile.proto.ProjectSummary
import dev.trek.mobile.proto.ServerMessage
import dev.trek.mobile.proto.ThreadSummary
import dev.trek.mobile.store.Pairing
import dev.trek.mobile.store.PairingStore
import dev.trek.mobile.store.answeredAt
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import okhttp3.OkHttpClient

/** A thread and the computer it's on. Its key is qualified, `host:id`, so two computers never collide. */
data class HostThread(val hostId: String, val thread: ThreadSummary) {
    val key: String get() = "$hostId:${thread.id}"
}

/** What a paired computer looks like on screen. */
data class HostUi(
    val hostId: String,
    val name: String,
    val state: ConnectionState,
    val transport: Transport,
    val address: String,
    val version: String? = null,
    val features: List<String> = emptyList(),
) {
    val encrypted: Boolean get() = transport.isEncrypted
    val fingerprintShort: String? get() = (transport as? Transport.Tls)?.pin?.short
}

/** A pairing under way, as the pairing screen shows it. */
sealed interface PairingUi {
    /** "Pair with <name>?": nothing has been sent; the user compares the fingerprint first. */
    data class Confirm(val link: PairingLink, val typedPin: String? = null) : PairingUi {
        val shortFingerprint: String? get() = link.fingerprint?.let { Fingerprint.short(it) } ?: typedPin?.let { Fingerprint.short(it) }
        val encrypted: Boolean get() = link.fingerprint != null || typedPin != null
    }
    data class Working(val name: String, val detail: String) : PairingUi
    data class Failed(val text: String) : PairingUi
    data class Done(val name: String) : PairingUi
    /** It paired, but this phone knew that computer with another certificate: replace it? */
    data class Replace(val pairing: Pairing, val before: String, val now: String) : PairingUi
}

data class UiState(
    val hosts: List<HostUi> = emptyList(),
    val threads: List<HostThread> = emptyList(),
    val projects: Map<String, List<ProjectSummary>> = emptyMap(),
    val agents: Map<String, List<AgentOption>> = emptyMap(),
    val pairing: PairingUi? = null,
    val loaded: Boolean = false,
)

/**
 * Every paired computer, each with a connection of its own, and their threads merged in one list.
 * A pairing that fails, or a link that drops, leaves the others running.
 */
class AppModel(
    private val store: PairingStore,
    private val http: OkHttpClient,
    private val scope: CoroutineScope,
    private val appVersion: String,
    private val deviceName: () -> String,
) {
    private val _ui = MutableStateFlow(UiState())
    val ui: StateFlow<UiState> = _ui.asStateFlow()

    private val connections = java.util.concurrent.ConcurrentHashMap<String, TrekConnection>()
    private var pairingConnection: TrekConnection? = null

    /** Hooks other parts of the app (notifications, the thread screen) listen on. */
    val messageListeners = mutableListOf<(hostId: String, ServerMessage) -> Unit>()

    fun start() {
        val pairings = store.all()
        _ui.update { s -> s.copy(hosts = pairings.map { it.toUi(ConnectionState.Stopped) }, loaded = true) }
        for (p in pairings) connect(p)
    }

    fun connection(hostId: String): TrekConnection? = connections[hostId]

    /** Back in front or the network changed: every connection checks itself. */
    fun wake() {
        connections.values.forEach { it.wake() }
    }

    private fun connect(p: Pairing) {
        connections.remove(p.hostId)?.stop()
        val hostId = p.hostId
        lateinit var conn: TrekConnection
        // A connection that was replaced or unpaired may still deliver what it had queued: drop that.
        fun current() = connections[hostId] === conn
        conn = TrekConnection(
            base = http,
            parent = scope,
            auth = TrekConnection.Auth.Hello(store.deviceId, p.token),
            transport = p.transport,
            candidates = { store.all().firstOrNull { it.hostId == hostId }?.candidates ?: emptyList() },
            appVersion = appVersion,
            name = { _ui.value.hosts.firstOrNull { it.hostId == hostId }?.name ?: p.name },
            listener = object : TrekConnection.Listener {
                override fun onState(state: ConnectionState) {
                    if (current()) setHost(hostId) { it.copy(state = state) }
                }
                override fun onWelcome(host: HostInfo, address: String, routes: List<String>, features: List<String>) {
                    if (!current()) return
                    // Remembering the address that answered is a nicety: a failed write mustn't stop the connection.
                    runCatching { store.update(hostId) { it.answeredAt(address, dialable(routes, it.transport)).copy(name = host.name) } }
                    setHost(hostId) { it.copy(name = host.name, address = address, version = host.version, features = features) }
                }
                override fun onMessage(message: ServerMessage) {
                    if (current()) received(hostId, message)
                }
            },
        )
        connections[hostId] = conn
        conn.start()
    }

    private fun setHost(hostId: String, change: (HostUi) -> HostUi) {
        _ui.update { s -> s.copy(hosts = s.hosts.map { if (it.hostId == hostId) change(it) else it }) }
    }

    private fun received(hostId: String, m: ServerMessage) {
        when (m) {
            is ServerMessage.Snapshot -> _ui.update { s ->
                s.copy(
                    threads = s.threads.filter { it.hostId != hostId } + rows(hostId, m.threads),
                    projects = s.projects + (hostId to m.projects),
                    agents = s.agents + (hostId to m.agents),
                )
            }
            is ServerMessage.Thread -> _ui.update { s ->
                val row = HostThread(hostId, m.thread)
                val i = s.threads.indexOfFirst { it.key == row.key }
                s.copy(threads = if (i >= 0) s.threads.toMutableList().also { it[i] = row } else s.threads + row)
            }
            is ServerMessage.ThreadRemoved -> _ui.update { s ->
                s.copy(threads = s.threads.filterNot { it.hostId == hostId && it.thread.id == m.threadId })
            }
            else -> Unit
        }
        messageListeners.toList().forEach { it(hostId, m) }
    }

    // Pairing

    /** A link scanned or opened: show the confirmation. Nothing is sent yet. */
    fun offer(link: PairingLink) {
        if (link.fingerprint == null && !Address.isLocal(link.address)) {
            _ui.update { it.copy(pairing = PairingUi.Failed(PLAIN_FAR)) }
            return
        }
        _ui.update { it.copy(pairing = PairingUi.Confirm(link)) }
    }

    /**
     * Typed pairing: `host:port`, the code, and the short fingerprint the computer shows beside it
     * (empty only for a computer that doesn't serve TLS, which the confirmation warns about).
     * Returns what's wrong, or null when the confirmation is up.
     */
    fun offerTyped(address: String, code: String, fingerprint: String): String? {
        val a = address.trim()
        if (a.isEmpty() || !a.contains(':')) return "Enter the address with its port, as the computer shows it: 192.168.1.20:7420."
        val c = code.trim().uppercase()
        if (c.isEmpty()) return "Enter the pairing code."
        val fp = fingerprint.trim()
        val prefix = if (fp.isEmpty()) null else Fingerprint.typedPrefix(fp) ?: return "The fingerprint is 16 letters and digits, like ABCD-1234-EF56-7890."
        if (prefix == null && !Address.isLocal(a)) return PLAIN_FAR
        _ui.update { it.copy(pairing = PairingUi.Confirm(PairingLink(address = a, code = c, fingerprint = null), typedPin = prefix)) }
        return null
    }

    fun cancelPairing() {
        pairingConnection?.stop()
        pairingConnection = null
        _ui.update { it.copy(pairing = null) }
    }

    /** The user confirmed (and, for plain `ws://`, chose "Pair without encryption"). */
    fun pair(confirm: PairingUi.Confirm) {
        pairingConnection?.stop()
        val link = confirm.link
        val transport: Transport = when {
            link.fingerprint != null -> Transport.Tls(CertificatePin.Full(link.fingerprint))
            confirm.typedPin != null -> Transport.Tls(CertificatePin.Prefix(confirm.typedPin))
            else -> Transport.Plain
        }
        val label = link.name ?: link.address
        _ui.update { it.copy(pairing = PairingUi.Working(label, "Connecting to $label…")) }
        val addresses = listOf(link.address) + link.alternates
        lateinit var conn: TrekConnection
        // Cancelled, dismissed or replaced: whatever this attempt still had queued no longer counts.
        fun current() = pairingConnection === conn
        conn = TrekConnection(
            base = http,
            parent = scope,
            auth = TrekConnection.Auth.Pair(link.code, store.deviceId, deviceName()),
            transport = transport,
            candidates = { addresses },
            appVersion = appVersion,
            name = { label },
            listener = object : TrekConnection.Listener {
                override fun onState(state: ConnectionState) {
                    val now = _ui.value.pairing
                    if (!current() || now !is PairingUi.Working) return
                    when (state) {
                        is ConnectionState.Searching -> _ui.update { it.copy(pairing = PairingUi.Working(label, state.detail)) }
                        is ConnectionState.Unauthorized -> _ui.update { it.copy(pairing = PairingUi.Failed(state.text)) }
                        is ConnectionState.Refused -> _ui.update { it.copy(pairing = PairingUi.Failed(state.text)) }
                        else -> Unit
                    }
                }

                override fun onPaired(token: String, host: HostInfo, transport: Transport, address: String, routes: List<String>) {
                    if (!current()) return
                    val pairing = Pairing(
                        hostId = host.id,
                        name = host.name,
                        address = address,
                        routes = dialable(routes, transport).ifEmpty { addresses },
                        transport = transport,
                        token = token,
                    )
                    // The pairing link is done with either way: the computer's own connection says `hello`.
                    pairingConnection?.stop()
                    pairingConnection = null
                    val known = runCatching { store.all().firstOrNull { it.hostId == host.id } }.getOrNull()
                    when (val v = PairingCheck.judge(link, host, transport, known)) {
                        is PairingCheck.Verdict.Refuse -> _ui.update { it.copy(pairing = PairingUi.Failed(v.text)) }
                        is PairingCheck.Verdict.Ask -> _ui.update {
                            it.copy(pairing = PairingUi.Replace(pairing, v.before.transport.shortPin(), transport.shortPin()))
                        }
                        PairingCheck.Verdict.Keep -> keep(pairing)
                    }
                }
            },
        )
        pairingConnection = conn
        conn.start()
    }

    /** The user chose to replace a known computer whose certificate changed. */
    fun replace(confirm: PairingUi.Replace) {
        if (_ui.value.pairing == confirm) keep(confirm.pairing)
    }

    private fun keep(pairing: Pairing) {
        val saved = runCatching { store.save(pairing) }.isSuccess
        if (!saved) {
            _ui.update { it.copy(pairing = PairingUi.Failed("This phone couldn't save the pairing. Try again.")) }
            return
        }
        _ui.update { s ->
            s.copy(
                hosts = s.hosts.filter { it.hostId != pairing.hostId } + pairing.toUi(ConnectionState.Searching("Connecting…")),
                pairing = PairingUi.Done(pairing.name),
            )
        }
        connect(pairing)
    }

    /** Look for a computer afresh, after "Identity changed" (which waking doesn't retry). */
    fun retry(hostId: String) {
        store.all().firstOrNull { it.hostId == hostId }?.let(::connect)
    }

    private fun Transport.shortPin(): String = (this as? Transport.Tls)?.pin?.short ?: "none (unencrypted)"

    /** Only the routes that could be dialled over this transport. */
    private fun dialable(routes: List<String>, transport: Transport): List<String> =
        routes.filter { Address.url(it, transport.isEncrypted) != null }

    fun dismissPairing() {
        pairingConnection?.stop()
        pairingConnection = null
        _ui.update { it.copy(pairing = null) }
    }

    /** Forget a computer: its pairing, its connection and its threads. The others keep running. */
    fun unpair(hostId: String) {
        connections.remove(hostId)?.stop()
        store.remove(hostId)
        _ui.update { s ->
            s.copy(
                hosts = s.hosts.filter { it.hostId != hostId },
                threads = s.threads.filter { it.hostId != hostId },
                projects = s.projects - hostId,
                agents = s.agents - hostId,
            )
        }
    }

    private fun Pairing.toUi(state: ConnectionState) = HostUi(hostId, name, state, transport, address)

    private companion object {
        const val PLAIN_FAR = "Without the fingerprint, this phone pairs only with a computer on this network or your tailnet. " +
            "Enter the fingerprint your computer shows beside the code."
    }
}

/** A computer's threads as rows: one per id, whatever it sent, as the list keys its rows by them. */
internal fun rows(hostId: String, threads: List<ThreadSummary>): List<HostThread> =
    threads.distinctBy { it.id }.map { HostThread(hostId, it) }
