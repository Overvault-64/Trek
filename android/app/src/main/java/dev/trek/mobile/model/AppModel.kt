package dev.trek.mobile.model

import dev.trek.mobile.net.Address
import dev.trek.mobile.net.CertificatePin
import dev.trek.mobile.net.ConnectionState
import dev.trek.mobile.net.Fingerprint
import dev.trek.mobile.net.PairingLink
import dev.trek.mobile.demo.DemoHost
import dev.trek.mobile.demo.DemoStage
import dev.trek.mobile.net.HostLink
import dev.trek.mobile.net.TrekConnection
import dev.trek.mobile.net.Transport
import dev.trek.mobile.proto.Access
import dev.trek.mobile.proto.CardAction
import dev.trek.mobile.proto.AgentOption
import dev.trek.mobile.proto.AgentRef
import dev.trek.mobile.proto.Consult
import dev.trek.mobile.proto.ImageUpload
import dev.trek.mobile.proto.Uploads
import dev.trek.mobile.proto.effortLabel
import dev.trek.mobile.proto.HostInfo
import dev.trek.mobile.proto.ProjectSummary
import dev.trek.mobile.proto.RunState
import dev.trek.mobile.proto.SearchReply
import dev.trek.mobile.proto.ServerMessage
import dev.trek.mobile.proto.ThreadSummary
import dev.trek.mobile.store.Pairing
import dev.trek.mobile.store.PairingStore
import dev.trek.mobile.store.answeredAt
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.AnswerResponse
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.Feature
import dev.trek.mobile.proto.HomeMessage
import dev.trek.mobile.proto.MachineInfoReply
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.channels.BufferOverflow
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import dev.trek.mobile.proto.Note
import dev.trek.mobile.proto.NoteReply
import kotlinx.coroutines.withContext
import kotlinx.coroutines.Dispatchers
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
    /** The computer lets a phone allow a request for the rest of a session (null: not heard yet). */
    val sessionApprovals: Boolean? = null,
    /** The computer's "New thread" defaults and its follow-up setting (steer or queue), once heard. */
    val defaultAgent: String? = null,
    val defaultModel: String? = null,
    val defaultEffort: String? = null,
    val followUp: String? = null,
    /** What it is ("macos", "windows", "linux"), once it has said. */
    val platform: String? = null,
    /** How the computer looks, and whether it has said (its snapshot has come). */
    val look: MacLook? = null,
    val lookHeard: Boolean = false,
) {
    val kind: MachineKind get() = MachineKind.of(platform)
    val connected: Boolean get() = state is ConnectionState.Connected
    /** It should be there and isn't. The demo coming up is neither. */
    val isAway: Boolean get() = !connected && state != ConnectionState.Stopped && !(hostId == DemoHost.ID && version == null)
    /** No "New thread" while the computer can't be trusted or has refused this phone. */
    val canStart: Boolean get() = state !is ConnectionState.IdentityChanged && state !is ConnectionState.Unauthorized
    /** It answers, but its owner hasn't let this phone in yet. */
    val notLetIn: Boolean get() = state is ConnectionState.Refused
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

/** One open thread: its transcript, and why it couldn't load, if it couldn't. */
data class ThreadUi(
    val store: ThreadStore = ThreadStore(),
    val error: String? = null,
    /** A page of earlier items is on its way. */
    val loadingEarlier: Boolean = false,
)

/** A short message over the screen in front. */
data class Shown(val text: String, val error: Boolean)

data class UiState(
    val hosts: List<HostUi> = emptyList(),
    val threads: List<HostThread> = emptyList(),
    val projects: Map<String, List<ProjectSummary>> = emptyMap(),
    val agents: Map<String, List<AgentOption>> = emptyMap(),
    /** Computers that let a thread run with full access. */
    val fullAccess: Set<String> = emptySet(),
    val pairing: PairingUi? = null,
    val loaded: Boolean = false,
    /** The demo's pretend computer is the one shown: no computer is paired. */
    val demo: Boolean = false,
    /** Rows the list leaves out, by key: sub-agents' threads, threads opened from elsewhere. */
    val unlisted: Map<String, HostThread> = emptyMap(),
    /** The machine picked for the tabs that show one at a time, by its id. */
    val pickedHost: String? = null,
) {
    /**
     * The machine Search, Basecamp, Usage and Notes read from: the one picked, else the first
     * connected, else the first paired.
     */
    val selected: HostUi?
        get() = hosts.firstOrNull { it.hostId == pickedHost } ?: hosts.firstOrNull { it.connected } ?: hosts.firstOrNull()
}

/** A thread asked for, in the words typed: null until the computer answers, then its key or why not. */
data class Starting(val id: Long, val typed: String, val result: Result<String>? = null) {
    val pending: Boolean get() = result == null
}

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
    /** Whether the demo was left on when the app last ran. */
    private val demoFlag: DemoFlag = DemoFlag.InMemory(),
    /** Services' logos and bots' pictures, as the computers draw them. */
    val icons: IconStore = IconStore(null),
    /** Settings › Appearance, and the look and art it comes to. */
    val looks: LookStore = LookStore(MapPrefs()) { it == DemoHost.ID },
    /** What's remembered between launches besides the look: the machine picked. */
    private val kept: Prefs = MapPrefs(),
) {
    private val _ui = MutableStateFlow(UiState(pickedHost = kept.string(PICKED_HOST)))
    val ui: StateFlow<UiState> = _ui.asStateFlow()

    private val connections = java.util.concurrent.ConcurrentHashMap<String, HostLink>()
    private var pairingConnection: TrekConnection? = null

    /** Hooks other parts of the app (notifications, the thread screen) listen on. */
    val messageListeners = java.util.concurrent.CopyOnWriteArrayList<(hostId: String, ServerMessage) -> Unit>()

    /** Short messages for the screen in front ("Settled", "Not sent", the computer's refusal). */
    // Held until a screen shows them: one that comes while no screen listens isn't lost.
    private val _starting = MutableStateFlow<Starting?>(null)
    /** The thread last asked for from the new-thread sheet, and how it went. */
    val starting: StateFlow<Starting?> = _starting.asStateFlow()

    private val _notices = Channel<Toast>(16, BufferOverflow.DROP_OLDEST)
    val notices: Flow<Toast> = _notices.receiveAsFlow()

    private val open = java.util.concurrent.ConcurrentHashMap<String, MutableStateFlow<ThreadUi>>()

    /** The thread a qualified key names, on whichever computer has it. */
    fun row(key: String): HostThread? = _ui.value.threads.firstOrNull { it.key == key } ?: _ui.value.unlisted[key]

    /** A thread's transcript as a flow; [openThread] fills it. */
    fun thread(key: String): StateFlow<ThreadUi> = open.getOrPut(key) { MutableStateFlow(ThreadUi()) }

    /** The thread's screen came up: subscribe to its transcript (the last 200 items). */
    fun openThread(key: String) {
        val flow = open.getOrPut(key) { MutableStateFlow(ThreadUi()) }
        subscribe(key, flow, afterSeq = null)
    }

    /** The thread's screen went: the computer can stop sending it. */
    fun closeThread(key: String) {
        val (hostId, threadId) = split(key) ?: return
        open.remove(key)
        connections[hostId]?.send(ClientMessage.Unsubscribe(threadId))
    }

    fun markSeen(key: String) {
        val (hostId, threadId) = split(key) ?: return
        connections[hostId]?.send(ClientMessage.MarkSeen(threadId))
    }

    private val seen = SeenPolicy()
    @Volatile private var showing: String? = null
    @Volatile private var active = true

    /** The thread whose screen is in view (null: none), for telling the computer it's being read. */
    fun showing(key: String?) {
        val was = showing
        showing = key
        if (was != null && was != key) seen.forget(was)
        key?.let(::noteSeen)
    }

    /** A thread's screen went: forget it, unless another thread's screen has come since. */
    fun stopShowing(key: String) {
        if (showing == key) showing(null)
    }

    /** The app came to the front or went away. */
    fun active(front: Boolean) {
        active = front
        if (front) showing?.let(::noteSeen)
    }

    /** Something happened in `key` that the computer may count as unread: see [SeenPolicy]. */
    private fun noteSeen(key: String) {
        val now = System.currentTimeMillis()
        when (val v = seen.note(key, showing == key, active, now)) {
            SeenPolicy.Verdict.Send -> markSeen(key)
            is SeenPolicy.Verdict.Wait -> scope.launch {
                delay(v.ms)
                if (seen.due(key, showing == key, active, System.currentTimeMillis()) == SeenPolicy.Verdict.Send) markSeen(key)
            }
            SeenPolicy.Verdict.No -> Unit
        }
    }

    private fun subscribe(key: String, flow: MutableStateFlow<ThreadUi>, afterSeq: Long?) {
        val (hostId, threadId) = split(key) ?: return
        val conn = connections[hostId] ?: return
        scope.launch {
            try {
                // The reply is applied where every message is, in arrival order (`received`).
                conn.request(ClientMessage.Subscribe(threadId, afterSeq = afterSeq, limit = 200), timeoutMs = 20_000)
            } catch (e: RequestFailed) {
                if (!flow.value.store.loaded) flow.update { it.copy(error = e.message) }
            }
        }
    }

    /**
     * The page of items before the first one held, when the computer has more: asked for when the
     * reader reaches the top. A page for a transcript rewritten meanwhile is dropped. True when a
     * page was asked for: `loadingEarlier` then goes back to false once it's in, dropped or refused.
     */
    fun loadEarlier(key: String): Boolean {
        val flow = open[key] ?: return false
        val now = flow.value
        val before = now.store.pageBefore
        if (!now.store.more || now.loadingEarlier || before == null) return false
        val (hostId, threadId) = split(key) ?: return false
        val conn = connections[hostId] ?: return false
        flow.update { it.copy(loadingEarlier = true) }
        val generation = now.store.generation
        scope.launch {
            try {
                val reply = conn.request(ClientMessage.TranscriptBefore(threadId, before, limit = 200), timeoutMs = 20_000)
                if (reply is ServerMessage.TranscriptPage) flow.update {
                    if (it.store.generation != generation) it.copy(loadingEarlier = false)
                    else it.copy(store = it.store.page(reply.items, reply.more), loadingEarlier = false)
                } else flow.update { it.copy(loadingEarlier = false) }
            } catch (e: RequestFailed) {
                flow.update { it.copy(loadingEarlier = false) }
                // Rewound meanwhile: the next scroll to the top asks afresh.
                if (e.code != "not_found") notice(e.message ?: "Couldn't load earlier messages.")
            }
        }
        return true
    }

    /** What was typed in a thread's composer and not sent: kept while the app runs. */

    private val drafts = java.util.concurrent.ConcurrentHashMap<String, String>()

    /** What a thread's composer holds besides its words: one per thread while the app runs, as its draft. */
    private val attached = java.util.concurrent.ConcurrentHashMap<String, ComposerAttachments>()
    fun attachments(key: String): ComposerAttachments = attached.getOrPut(key) { ComposerAttachments() }

    private val _draftResets = kotlinx.coroutines.flow.MutableSharedFlow<String>(extraBufferCapacity = 16)
    /** A thread's draft changed behind its screen (by its key): a composer showing it reads it again. */
    val draftResets: kotlinx.coroutines.flow.SharedFlow<String> = _draftResets
    fun draft(key: String): String = drafts[key].orEmpty()
    fun keepDraft(key: String, text: String) {
        if (text.isEmpty()) drafts.remove(key) else drafts[key] = text
    }

    /**
     * Sends a message to a thread: `mode` steer (into the running turn) or queue (after it), null
     * on an idle thread. Null when the computer took it, else its words.
     */
    suspend fun send(
        key: String, text: String, mode: String?, consult: Consult? = null,
        images: List<ImageUpload> = emptyList(), files: List<String> = emptyList(),
    ): String? = sendFor(key, text, mode, consult, images, files)?.message?.let { "$it What you typed stays here." }

    /** As [send], with the refusal itself (its code says whether a file it names was gone). */
    private suspend fun sendFor(
        key: String, text: String, mode: String?, consult: Consult?, images: List<ImageUpload>, files: List<String>,
    ): RequestFailed? {
        val (hostId, threadId) = split(key) ?: return RequestFailed("That thread isn't here any more.")
        val conn = connections[hostId] ?: return RequestFailed("That computer isn't paired any more.")
        return try {
            // Photos make a message bigger and slower to take.
            conn.request(ClientMessage.Send(threadId, text, mode, consult, images, files), timeoutMs = if (images.isEmpty() && files.isEmpty()) 60_000 else 120_000)
            null
        } catch (e: RequestFailed) {
            e
        }
    }

    /**
     * Sends a message whose videos and files go up first (feature `uploads`), in the app's own
     * scope, with the thread's composer locked meanwhile: each file that isn't on the thread's
     * computer yet goes a piece at a time, its tile showing how far it got; then the message names
     * them. Once it's gone the composer empties (its words too, if they're still those typed);
     * if it didn't, all stays, and a refusal is said. `done` gets the refusal, or null.
     */
    fun sendWithFiles(
        key: String, text: String, typed: String, mode: String?, consult: Consult?, photos: List<PickedPhoto>, files: List<PickedFile>,
        done: (String?) -> Unit,
    ) {
        val composer = attachments(key)
        composer.uploading = true
        scope.launch {
            var failed: Pair<String, Boolean>? = "The message didn't go." to false
            try {
                failed = try {
                    val images = withContext(Dispatchers.Default) { photos.mapNotNull { it.upload() } }
                    val ids = upload(key, files) { id, f -> withContext(Dispatchers.Main) { composer.change(id, f) } }
                    sendFor(key, text, mode, consult, images, ids)?.let { (it.message ?: "The computer didn't take that.") to (it.code == "bad_request") }
                } catch (e: RequestFailed) {
                    (e.message ?: "A file didn't go.") to false
                } catch (e: kotlinx.coroutines.CancellationException) {
                    throw e
                } catch (e: Throwable) {
                    // Out of memory or anything else: said, and the composer is the user's again.
                    "The message didn't go: ${e.message ?: e.javaClass.simpleName}" to false
                }
            } finally {
                // Whatever happened, the composer doesn't stay locked.
                withContext(kotlinx.coroutines.NonCancellable + Dispatchers.Main) {
                    composer.uploading = false
                    val result = failed
                    if (result == null) {
                        if (draft(key).trim() == typed) {
                            keepDraft(key, "")
                            _draftResets.tryEmit(key)
                        }
                        composer.clear()
                    } else {
                        // The computer didn't take the message: a file it names may be gone from it, so
                        // they go again next time.
                        if (result.second) files.forEach { f -> composer.change(f.id) { it.copy(sent = null) } }
                        notice(result.first)
                    }
                    done(result?.first)
                }
            }
        }
    }

    /** Sends each of `files` that isn't on `key`'s computer yet, one after another. Their upload ids, in order. */
    private suspend fun upload(key: String, files: List<PickedFile>, change: suspend (String, (PickedFile) -> PickedFile) -> Unit): List<String> {
        val (hostId, _) = split(key) ?: throw RequestFailed("That thread isn't here any more.")
        return uploadTo(hostId, files, change)
    }

    /** As [upload], to a computer. */
    private suspend fun uploadTo(hostId: String, files: List<PickedFile>, change: suspend (String, (PickedFile) -> PickedFile) -> Unit): List<String> {
        if (files.isEmpty()) return emptyList()
        val conn = connections[hostId] ?: throw RequestFailed("That computer isn't paired any more.")
        val ids = mutableListOf<String>()
        for (file in files) {
            val sent = file.sent
            if (sent != null && sent.first == hostId) {
                ids.add(sent.second)
                continue
            }
            change(file.id) { it.copy(progress = 0.0) }
            try {
                val id = uploadOne(conn, file) { fraction -> change(file.id) { it.copy(progress = fraction) } }
                change(file.id) { it.copy(progress = null, sent = hostId to id) }
                ids.add(id)
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                change(file.id) { it.copy(progress = null) }
                throw e as? RequestFailed ?: RequestFailed("Couldn't read ${file.name}")
            }
        }
        return ids
    }

    /** One file, a piece at a time: each waits for the computer to have the one before, so a refusal stops it there. */
    private suspend fun uploadOne(conn: HostLink, file: PickedFile, progress: suspend (Double) -> Unit): String {
        val id = java.util.UUID.randomUUID().toString()
        val total = file.file.length()
        Uploads.tooBig(file.name, total)?.let { throw RequestFailed(it) }
        for ((offset, length) in Uploads.pieces(total)) {
            val data = withContext(Dispatchers.IO) { file.piece(offset, length) }
            when (val reply = conn.request(ClientMessage.UploadPart(id, file.name, total, offset, data, from = Uploads.FROM), timeoutMs = 120_000)) {
                is ServerMessage.UploadProgress -> {
                    progress(reply.received.toDouble() / maxOf(1L, reply.total))
                    if (reply.done) return id
                }
                else -> throw RequestFailed("The computer answered something else while ${file.name} was going up")
            }
        }
        throw RequestFailed("The computer didn't say it had all of ${file.name}")
    }

    /** Image `index` of message `itemId` in thread `key`, as the computer sends it, kept while the app runs. */
    suspend fun attachment(key: String, itemId: String, index: Int, maxPx: Int, long: String): android.graphics.Bitmap? {
        val cacheKey = "$key/$itemId/$index@$maxPx/$long"
        pictures.get(cacheKey)?.let { return it }
        val (hostId, threadId) = split(key) ?: return null
        val conn = connections[hostId] ?: return null
        val reply = runCatching { conn.request(ClientMessage.Attachment(threadId, itemId, index, maxPx, long), timeoutMs = 60_000) }.getOrNull()
        val image = (reply as? ServerMessage.AttachmentImage)?.let { withContext(Dispatchers.Default) { Picking.decode(it.data) } } ?: return null
        pictures.put(cacheKey, image)
        return image
    }

    /** Messages' pictures, by thread, item, index and size. */
    // 64 MB of pixels, as on the iPhone; each picture is under 24 MB as decoded (Picking.decode).
    private val pictures = object : android.util.LruCache<String, android.graphics.Bitmap>(64 shl 20) {
        override fun sizeOf(key: String, value: android.graphics.Bitmap) = value.byteCount
    }

    /**
     * Sends in the app's own scope, so a message that doesn't go is never lost with its screen: its
     * words go back in the draft, ahead of anything typed since (as on the iPhone), and the notice
     * says why. `done` gets the refusal, or null.
     */
    fun sendLater(key: String, text: String, mode: String?, consult: Consult? = null, photos: List<PickedPhoto> = emptyList(), done: (String?) -> Unit) {
        scope.launch {
            // Photos as they go: smaller JPEGs, made off the main thread.
            val images = withContext(Dispatchers.Default) { photos.mapNotNull { it.upload() } }
            val failed = send(key, text, mode, consult, images)
            // On the main thread, in step with the typing it merges with.
            withContext(Dispatchers.Main) {
                if (failed != null) {
                    val typed = draft(key)
                    keepDraft(key, if (typed.isBlank()) text else text + "\n" + typed)
                    // Its photos too, ahead of any picked since.
                    attachments(key).photos.addAll(0, photos)
                    _draftResets.tryEmit(key)
                    notice(failed)
                }
                done(failed)
            }
        }
    }

    /**
     * Changes a thread's agent, model, effort, access or plan mode. The row shows it at once; if
     * the computer refuses, it goes back as it was and the notice says why.
     */
    fun setPrefs(key: String, prefs: ClientMessage.SetPrefs) {
        val (hostId, threadId) = split(key) ?: return
        val conn = connections[hostId] ?: return
        val before = row(key)?.thread ?: return
        val agents = _ui.value.agents[hostId].orEmpty()
        val agent = agents.firstOrNull { it.key == (prefs.agent ?: before.agent.key) }
        val model = prefs.model?.let { id -> agent?.models?.firstOrNull { it.id == id } }
        val after = before.copy(
            agent = agent?.let { AgentRef(it.key, it.name, it.logo) } ?: before.agent,
            model = prefs.model ?: before.model,
            model_label = if (prefs.model != null) model?.label?.ifEmpty { null } ?: prefs.model else before.model_label,
            effort = prefs.effort ?: before.effort,
            effort_label = prefs.effort?.let(::effortLabel) ?: before.effort_label,
            access = prefs.access ?: before.access,
            plan = prefs.plan ?: before.plan,
        )
        patchRow(key) { after }
        scope.launch {
            try {
                conn.request(prefs.copy(threadId = threadId), timeoutMs = 30_000)
            } catch (e: RequestFailed) {
                // Back as it was, unless the computer has sent a newer row since.
                patchRow(key) { if (it == after) before else it }
                notice(e.message ?: "The computer didn't take that.")
            }
        }
    }

    internal fun patchRow(key: String, change: (ThreadSummary) -> ThreadSummary) = _ui.update { s ->
        s.copy(
            threads = s.threads.map { if (it.key == key) it.copy(thread = change(it.thread)) else it },
            unlisted = s.unlisted[key]?.let { s.unlisted + (key to it.copy(thread = change(it.thread))) } ?: s.unlisted,
        )
    }

    /**
     * The computer the tabs read from (Basecamp, Notes, Usage): [UiState.selected].
     */
    fun mainHost(): String? = _ui.value.selected?.hostId

    /** Picks the machine those tabs read from. */
    fun pickMachine(hostId: String) {
        kept.set(PICKED_HOST, hostId)
        _ui.update { it.copy(pickedHost = hostId) }
    }

    /** Asks a computer for something a screen reads itself. Throws [RequestFailed] with its words. */
    suspend fun ask(hostId: String, message: ClientMessage, timeoutMs: Long = 30_000): ServerMessage.Reply {
        val conn = connections[hostId] ?: throw RequestFailed("That computer isn't paired any more.")
        return conn.request(message, timeoutMs) as? ServerMessage.Reply
            ?: throw RequestFailed("The computer answered something else. Update Trek on it.", RequestFailed.UNREADABLE)
    }

    /**
     * A request answered with a plain `ack` (a deleted note, say): nothing comes back, only
     * whether it went. Any other answer that isn't an error counts too.
     */
    suspend fun tell(hostId: String, message: ClientMessage, timeoutMs: Long = 30_000) {
        val conn = connections[hostId] ?: throw RequestFailed("That computer isn't paired any more.")
        conn.request(message, timeoutMs)
    }

    // The version of each open note that the next save is made from ("host/note" to its
    // `modified`), and one save at a time per note: a second save sent before the first came back
    // would be refused as a change on the computer.
    private val noteBases = java.util.concurrent.ConcurrentHashMap<String, Long>()
    private val noteLocks = java.util.concurrent.ConcurrentHashMap<String, Mutex>()

    /** A note opened on a screen: its saves go from this version, unless one is known already. */
    fun noteOpened(hostId: String, note: Note, fresh: Boolean) {
        val key = "$hostId/${note.id}"
        if (fresh) noteBases[key] = note.modified else noteBases.putIfAbsent(key, note.modified)
    }

    /**
     * Saves a note's words over the version it was opened at (or over anything, [force]d) and
     * returns the computer's copy. A change on the computer meanwhile is a [RequestFailed] with
     * the code `conflict`.
     */
    suspend fun saveNote(hostId: String, noteId: String, body: String, force: Boolean = false): Note {
        val key = "$hostId/$noteId"
        return noteLocks.getOrPut(key) { Mutex() }.withLock {
            val base = if (force) null else noteBases[key]
            val note = ask(hostId, ClientMessage.SaveNote(noteId, body, base)).read<NoteReply>().note
            noteBases[key] = note.modified
            note
        }
    }

    private val integrations = java.util.concurrent.ConcurrentHashMap<String, Integrations>()

    /** A computer's Bots and Connections, shared by the pages about them. */
    fun integrations(hostId: String): Integrations = integrations.getOrPut(hostId) {
        Integrations(hostId, { message, timeout -> ask(hostId, message, timeout) }, { takesSecrets(hostId) }, scope, { Dispatchers.Main.immediate })
    }

    /** A key typed here may go to this computer: over an encrypted link, or to the demo, on this phone. */
    fun takesSecrets(hostId: String): Boolean =
        hostId == DemoHost.ID || _ui.value.hosts.firstOrNull { it.hostId == hostId }?.encrypted == true

    // Said over whatever is in front: something done, or (error) something that went wrong.
    private val _shown = Channel<Shown>(8, BufferOverflow.DROP_OLDEST)
    val shown: Flow<Shown> = _shown.receiveAsFlow()

    fun show(text: String, error: Boolean = false) {
        _shown.trySend(Shown(text, error))
    }

    /** A note's words left unsaved as its screen went: saved from the app's own scope. */
    fun saveNoteLater(hostId: String, noteId: String, body: String) {
        scope.launch {
            try {
                saveNote(hostId, noteId, body)
            } catch (e: RequestFailed) {
                val name = _ui.value.hosts.firstOrNull { it.hostId == hostId }?.name ?: "your computer"
                notice(
                    if (e.code == "conflict") "That note changed on $name, so your last changes to it weren't saved."
                    else e.message ?: "Couldn't save the note.",
                )
            }
        }
    }

    /** A thread found outside the list (a search hit): its row is kept so its screen can open. */
    fun keepRow(hostId: String, thread: ThreadSummary) {
        val row = HostThread(hostId, thread)
        if (_ui.value.threads.none { it.key == row.key }) _ui.update { it.copy(unlisted = it.unlisted + (row.key to row)) }
    }

    /** What the agent's own sub-agent started by [callId] in thread [key] has done so far. */
    suspend fun subAgent(key: String, callId: String): dev.trek.mobile.proto.SubAgentView {
        val (hostId, threadId) = split(key) ?: throw RequestFailed("That thread isn't here any more.")
        return ask(hostId, ClientMessage.SubAgent(threadId, callId)).read()
    }

    /** Stops it (`stop`) or sends it [text] (`message`): where it stands after, or the computer's words. */
    suspend fun steerSubAgent(key: String, callId: String, action: String, text: String? = null): dev.trek.mobile.proto.SubAgentView {
        val (hostId, threadId) = split(key) ?: throw RequestFailed("That thread isn't here any more.")
        return ask(hostId, ClientMessage.SubAgentAction(threadId, callId, action, text)).read()
    }

    /** Stops the thread's running turn. Null when the computer took it, else its words. */
    suspend fun interrupt(key: String): String? {
        val (hostId, threadId) = split(key) ?: return "That thread isn't here any more."
        val conn = connections[hostId] ?: return "That computer isn't paired any more."
        return try {
            conn.request(ClientMessage.Interrupt(threadId), timeoutMs = 60_000)
            null
        } catch (e: RequestFailed) {
            e.message
        }
    }

    /**
     * Starts a thread in the app's own scope, with what the new-thread sheet holds besides its
     * words ([attachments] of [NEW_THREAD_DRAFT]): videos and files go up first. Once the computer
     * has it, what was typed and attached goes, even if the sheet went meanwhile (so it can't be
     * started twice). How it goes is in [starting], under the id this gives back.
     */
    fun startThread(
        hostId: String, projectId: String, agent: String, model: String?, typed: String, worktree: Boolean, study: StudyKind? = null,
        effort: String? = null, access: Access? = null, plan: Boolean = false,
    ): Long {
        val id = java.util.UUID.randomUUID().mostSignificantBits
        val held = attachments(NEW_THREAD_DRAFT)
        val photos = held.photos.toList()
        val files = held.files.toList()
        val words = typed.ifEmpty { Uploads.caption(photos.size, files.count { it.video }, files.count { !it.video }) }
        if (files.isNotEmpty()) held.uploading = true
        _starting.value = Starting(id, typed)
        scope.launch {
            var result = Result.failure<String>(RequestFailed("Couldn't start the thread."))
            try {
                result = try {
                    val images = withContext(Dispatchers.Default) { photos.mapNotNull { it.upload() } }
                    val ids = uploadTo(hostId, files) { file, f -> withContext(Dispatchers.Main) { held.change(file, f) } }
                    newThread(hostId, ClientMessage.NewThread(projectId, agent, model, words, worktree, study?.key, effort, access?.wire, plan, images, ids))
                } catch (e: kotlinx.coroutines.CancellationException) {
                    throw e
                } catch (e: Throwable) {
                    // A file that didn't go, or no memory for a photo: said, and the sheet is the user's again.
                    Result.failure(e)
                }
            } finally {
                withContext(kotlinx.coroutines.NonCancellable + Dispatchers.Main) {
                    held.uploading = false
                    result.onSuccess {
                        if (draft(NEW_THREAD_DRAFT).trim() == typed) {
                            keepDraft(NEW_THREAD_DRAFT, "")
                            _draftResets.tryEmit(NEW_THREAD_DRAFT)
                        }
                        held.sent(photos, files)
                    }.onFailure { e ->
                        // It didn't take the message: a file it names may be gone from it, so they go again.
                        if ((e as? RequestFailed)?.code == "bad_request") files.forEach { f -> held.change(f.id) { it.copy(sent = null) } }
                        notice(e.message ?: "Couldn't start the thread.")
                    }
                    _starting.update { if (it?.id == id) it.copy(result = result) else it }
                }
            }
        }
        return id
    }

    /** Asks a computer to start a thread: its key, or the computer's words. */
    private suspend fun newThread(hostId: String, ask: ClientMessage.NewThread): Result<String> {
        val conn = connections[hostId] ?: return Result.failure(RequestFailed("That computer isn't paired any more."))
        return try {
            val id = (conn.request(ask, timeoutMs = 180_000) as? ServerMessage.Ack)?.threadId
                ?: return Result.failure(RequestFailed("The computer started it but didn't say where. Look for it in the list."))
            Result.success("$hostId:$id")
        } catch (e: RequestFailed) {
            Result.failure(e)
        }
    }

    /**
     * Answers an approval, question or plan. Null when the computer took it, else its words. The
     * card stays until the computer says the request is resolved: Trek never answers by itself.
     */
    suspend fun answer(key: String, requestId: String, response: AnswerResponse): String? {
        val (hostId, threadId) = split(key) ?: return "That thread isn't here any more."
        val conn = connections[hostId] ?: return "That computer isn't paired any more."
        return try {
            conn.request(ClientMessage.Answer(threadId, requestId, response), timeoutMs = 60_000)
            null
        } catch (e: RequestFailed) {
            if (e.code == "conflict") "It was already answered." else e.message
        }
    }

    /**
     * Answers in the app's own scope, so a refusal still shows when the screen has gone meanwhile.
     * `done` gets the refusal, or null.
     */
    fun answerLater(key: String, requestId: String, response: AnswerResponse, done: (String?) -> Unit) {
        scope.launch {
            val refused = answer(key, requestId, response)
            refused?.let(::notice)
            done(refused)
        }
    }

    /**
     * Presses one of a card's buttons on the computer, in the app's own scope. The card's next
     * update shows how it goes; a refusal shows as a notice. `done` gets the refusal, or null.
     */
    fun cardAction(key: String, cardKey: String, action: CardAction, done: (String?) -> Unit = {}) {
        scope.launch {
            val refused = run {
                val (hostId, threadId) = split(key) ?: return@run "That thread isn't here any more."
                val conn = connections[hostId] ?: return@run "That computer isn't paired any more."
                try {
                    conn.request(ClientMessage.CardActionRequest(threadId, cardKey, action), timeoutMs = 60_000)
                    null
                } catch (e: RequestFailed) {
                    CardWords.refusal(e.message)
                }
            }
            refused?.let(::notice)
            done(refused)
        }
    }

    fun notice(text: String, isError: Boolean = true) {
        _notices.trySend(Toast(text, isError))
    }

    /** Each computer's Basecamp, as last told. */
    val basecamps = Basecamps({ id, range -> ask(id, ClientMessage.Basecamp(range)).read() }, ::later, ::notice)

    /** Each computer's plan usage, as last told. */
    val usages = Usages(
        { id -> ask(id, ClientMessage.Usage).read() },
        { id, credit -> (connections[id] ?: throw RequestFailed("That computer isn't paired any more.")).request(HomeMessage.UseReset(credit), timeoutMs = 60_000) },
        ::later, ::notice,
    )

    /** What the thread list's rows can do. */
    val actions = ThreadActions(this)

    /** Runs in the app's own scope: it goes on when the screen that asked has gone. */
    internal fun later(work: suspend () -> Unit) {
        scope.launch { work() }
    }

    private fun split(key: String): Pair<String, String>? {
        val i = key.indexOf(':')
        return if (i > 0) key.substring(0, i) to key.substring(i + 1) else null
    }

    /** After a reconnect, every open thread of that computer picks up where it was. */
    private fun resubscribe(hostId: String) {
        for ((key, flow) in open) {
            if (!key.startsWith("$hostId:")) continue
            val seq = flow.value.store.seq.takeIf { flow.value.store.loaded }
            subscribe(key, flow, seq)
        }
    }

    /** The paired computers "Match your Mac" can follow. */
    fun lookComputers(ui: UiState = _ui.value): List<LookComputer> = ui.hosts.map { LookComputer(it.hostId, it.name, it.lookHeard, it.look) }

    /** The computer "Match your Mac" follows; null forgets the pick. */
    fun followLookOf(hostId: String?) {
        looks.set(AppearanceKey.LOOK_HOST, hostId)
        looks.follow(lookComputers().followedLook(hostId))
    }

    init {
        scope.launch {
            // Not before the pairings are read: with none to follow the kept look would be judged on nothing.
            _ui.map { s -> if (s.loaded || s.demo) lookComputers(s) else null }.distinctUntilChanged()
                .collect { all -> all?.let { looks.follow(it.followedLook(looks.appearance.value.lookHost)) } }
        }
    }

    fun start() {
        val pairings = store.all()
        _ui.update { s -> s.copy(hosts = pairings.map { it.toUi(ConnectionState.Stopped) }, loaded = true) }
        for (p in pairings) connect(p)
        if (pairings.isEmpty() && demoFlag.on) startDemo() else if (pairings.isNotEmpty()) demoFlag.on = false
    }

    fun connection(hostId: String): HostLink? = connections[hostId]

    /** What Search was last told, and by which computer: it's there again after a thread, or a turn of the phone. */
    val searched = MutableStateFlow<Pair<String, SearchReply>?>(null)

    // The demo

    /**
     * Shows the demo: a pretend computer with invented threads, as on the iPhone. It stays on
     * across launches until a computer is paired or the user leaves it. For pictures and tests it
     * can be quiet or empty, or have a Windows computer beside it.
     */
    fun startDemo(stage: DemoStage = DemoStage.BUSY, second: Boolean = false) {
        if (connections.containsKey(DemoHost.ID)) return
        demoFlag.on = true
        connectDemo(DemoHost.ID, DemoHost.NAME, "macos", stage)
        if (second) connectDemo(DemoHost.PC, DemoHost.PC_NAME, "windows", stage)
    }

    /** For pictures and tests: how the demo's connection stands, once it has come up. */
    internal fun setDemoState(state: ConnectionState) = setHost(DemoHost.ID) { it.copy(state = state) }

    private fun connectDemo(hostId: String, name: String, platform: String, stage: DemoStage) {
        lateinit var link: DemoHost
        fun current() = connections[hostId] === link
        link = DemoHost(scope, object : TrekConnection.Listener {
            override fun onState(state: ConnectionState) {
                if (current()) setHost(hostId) { it.copy(state = state) }
            }
            override fun onWelcome(host: HostInfo, address: String, routes: List<String>, features: List<String>) {
                if (!current()) return
                setHost(hostId) { it.copy(name = host.name, address = address, version = host.version, features = features) }
                resubscribe(hostId)
                loadSettings(hostId)
                loadPlatform(hostId)
            }
            override fun onMessage(message: ServerMessage) {
                if (current()) received(hostId, message)
            }
        }, hostId, name, stage)
        connections[hostId] = link
        _ui.update { s ->
            s.copy(
                hosts = s.hosts.filter { it.hostId != hostId } +
                    HostUi(hostId, name, ConnectionState.Searching("Connecting…"), Transport.Plain, DemoHost.ADDRESS, platform = platform),
                demo = true,
            )
        }
        link.start()
    }

    /** Leaves the demo: its computer and threads go. */
    fun endDemo() {
        demoFlag.on = false
        if (connections[DemoHost.ID] == null && !_ui.value.demo) return
        forget(DemoHost.ID)
        forget(DemoHost.PC)
        _ui.update { it.copy(demo = false) }
    }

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
                    resubscribe(hostId)
                    loadSettings(hostId)
                    loadPlatform(hostId)
                }
                override fun onMessage(message: ServerMessage) {
                    if (current()) received(hostId, message)
                }
            },
        )
        connections[hostId] = conn
        conn.start()
    }

    /** The computer's settings a phone needs to know: for now, whether it may allow for a session. */
    private fun loadSettings(hostId: String) {
        val conn = connections[hostId] ?: return
        scope.launch {
            val reply = runCatching { conn.request(ClientMessage.Settings, 20_000) }.getOrNull()
            if (reply is ServerMessage.Settings && connections[hostId] === conn) {
                setHost(hostId) {
                    it.copy(
                        sessionApprovals = reply.sessionApprovals,
                        defaultAgent = reply.defaultAgent,
                        defaultModel = reply.defaultModel?.ifEmpty { null },
                        defaultEffort = reply.defaultEffort?.ifEmpty { null },
                        followUp = reply.followUp,
                    )
                }
            }
        }
    }

    /** What the computer is: its threads are marked with it when several are paired. */
    private fun loadPlatform(hostId: String) {
        val conn = connections[hostId] ?: return
        if (_ui.value.hosts.firstOrNull { it.hostId == hostId }?.features?.contains(Feature.MACHINES) != true) return
        scope.launch {
            val reply = runCatching { conn.request(HomeMessage.MachineInfo, 20_000) }.getOrNull() as? ServerMessage.Reply ?: return@launch
            val platform = runCatching { reply.read<MachineInfoReply>().platform }.getOrNull()?.ifEmpty { null } ?: return@launch
            if (connections[hostId] !== conn) return@launch
            setHost(hostId) { it.copy(platform = platform) }
            // Kept with the pairing: its mark holds while it's away. A failed write only loses that.
            runCatching { if (store.all().any { it.hostId == hostId && it.platform != platform }) store.update(hostId) { it.copy(platform = platform) } }
        }
    }

    private fun setHost(hostId: String, change: (HostUi) -> HostUi) {
        _ui.update { s -> s.copy(hosts = s.hosts.map { if (it.hostId == hostId) change(it) else it }) }
    }

    private fun received(hostId: String, m: ServerMessage) {
        when (m) {
            is ServerMessage.Snapshot -> _ui.update { s ->
                s.copy(
                    hosts = s.hosts.map { if (it.hostId == hostId) it.copy(look = m.look, lookHeard = true) else it },
                    threads = s.threads.filter { it.hostId != hostId } + rows(hostId, m.threads),
                    projects = s.projects + (hostId to m.projects),
                    agents = s.agents + (hostId to m.agents),
                    fullAccess = if (m.fullAccess) s.fullAccess + hostId else s.fullAccess - hostId,
                    unlisted = s.unlisted.filterKeys { !it.startsWith("$hostId:") } +
                        m.unlisted.map { HostThread(hostId, it) }.associateBy { it.key },
                )
            }
            is ServerMessage.Thread -> {
                val row = HostThread(hostId, m.thread)
                val before = _ui.value.threads.firstOrNull { it.key == row.key }?.thread
                _ui.update { s ->
                    val i = s.threads.indexOfFirst { it.key == row.key }
                    s.copy(threads = if (i >= 0) s.threads.toMutableList().also { it[i] = row } else s.threads + row)
                }
                val turnEnded = before?.runState == RunState.WORKING && m.thread.runState != RunState.WORKING
                if (m.thread.unseen || turnEnded) noteSeen(row.key)
            }
            is ServerMessage.ThreadRemoved -> _ui.update { s ->
                s.copy(threads = s.threads.filterNot { it.hostId == hostId && it.thread.id == m.threadId })
            }
            // A row the list leaves out (a sub-agent's, a thread opened from elsewhere): kept apart.
            is ServerMessage.Unlisted -> _ui.update { s ->
                val row = HostThread(hostId, m.thread)
                s.copy(unlisted = s.unlisted + (row.key to row))
            }
            is ServerMessage.ItemUpdate -> {
                val key = "$hostId:${m.threadId}"
                open[key]?.update { it.copy(store = it.store.upsert(m.item)) }
                // Outside a running turn, an item is news the computer may count as unread.
                if (row(key)?.thread?.runState != RunState.WORKING) noteSeen(key)
            }
            // Rewound, or this phone fell behind: subscribe afresh, whole.
            is ServerMessage.TranscriptReset -> open["$hostId:${m.threadId}"]?.let { subscribe("$hostId:${m.threadId}", it, afterSeq = null) }
            // A `subscribe` reply, in the order it came.
            is ServerMessage.Transcript -> open["$hostId:${m.threadId}"]?.update {
                it.copy(store = it.store.transcript(m.reset, m.items, m.seq, m.more), error = null)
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
        // A real computer replaces the demo's pretend one.
        endDemo()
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
        if (hostId == DemoHost.ID) return endDemo()
        forget(hostId)
    }

    private fun forget(hostId: String) {
        integrations.remove(hostId)
        if (looks.appearance.value.lookHost == hostId) looks.set(AppearanceKey.LOOK_HOST, null)
        connections.remove(hostId)?.stop()
        searched.update { it?.takeIf { (from) -> from != hostId } }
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

    private fun Pairing.toUi(state: ConnectionState) = HostUi(hostId, name, state, transport, address, platform = platform)

    companion object {
        private const val PICKED_HOST = "selectedHost"
        /** The new-thread screen's draft, beside the threads' own. */
        const val NEW_THREAD_DRAFT = "new-thread"
        private const val PLAIN_FAR = "Without the fingerprint, this phone pairs only with a computer on this network or your tailnet. " +
            "Enter the fingerprint your computer shows beside the code."
    }
}

/** A computer's threads as rows: one per id, whatever it sent, as the list keys its rows by them. */
internal fun rows(hostId: String, threads: List<ThreadSummary>): List<HostThread> =
    threads.distinctBy { it.id }.map { HostThread(hostId, it) }
