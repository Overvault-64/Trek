package dev.trek.mobile.model

import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.proto.ClientMessage
import dev.trek.mobile.proto.GetGitBranches
import dev.trek.mobile.proto.GetGitDiff
import dev.trek.mobile.proto.GetGitStatus
import dev.trek.mobile.proto.GitBranches
import dev.trek.mobile.proto.GitCommit
import dev.trek.mobile.proto.GitDiff
import dev.trek.mobile.proto.GitPush
import dev.trek.mobile.proto.GitStatus
import dev.trek.mobile.proto.GitSwitch
import dev.trek.mobile.proto.GitTarget
import dev.trek.mobile.proto.SetViewed
import dev.trek.mobile.proto.ThreadSummary
import dev.trek.mobile.proto.WorktreeMerge
import dev.trek.mobile.proto.WorktreeRemove
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.channels.BufferOverflow
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** Why a thread's git couldn't be read, in the computer's words. */
data class GitUnavailable(
    val text: String,
    /** The computer refused the request itself ("This thread has no folder of its own"): the Git button goes. */
    val refused: Boolean,
)

/** What the Git sheet shows, by thread key (`host:id`). */
data class GitUi(
    val status: Map<String, GitStatus> = emptyMap(),
    val branches: Map<String, GitBranches> = emptyMap(),
    /** A commit, push, switch, merge or removal is under way. */
    val busy: Set<String> = emptySet(),
    val unavailable: Map<String, GitUnavailable> = emptyMap(),
)

/**
 * The threads' git, as the iPhone's AppModel keeps it: each one's status and branches, what's
 * under way, and what the computer said when it couldn't read them. What's done or went wrong is
 * said over the sheet while one is up (it covers the app's own toasts), else over the app.
 */
class GitModel(private val app: AppModel, private val scope: CoroutineScope) {
    private val _ui = MutableStateFlow(GitUi())
    val ui: StateFlow<GitUi> = _ui.asStateFlow()

    // What a thread's sheet shows over itself, while one is up: by thread, so a late "Committed"
    // shows over its own thread's sheet and nowhere else, and what's queued goes when it closes.
    private val lock = Any()
    private val sheets = mutableMapOf<String, Int>()
    private val toasts = mutableMapOf<String, Channel<Shown>>()

    private fun toasts(key: String) = synchronized(lock) { toasts.getOrPut(key) { Channel(8, BufferOverflow.DROP_OLDEST) } }

    /** What [key]'s sheet shows over itself. */
    fun shown(key: String): Flow<Shown> = toasts(key).receiveAsFlow()

    /** A sheet of [key]'s came up (true) or went: while one is up, it says what's done there. */
    fun sheet(key: String, up: Boolean) = synchronized(lock) {
        val n = ((sheets[key] ?: 0) + if (up) 1 else -1).coerceAtLeast(0)
        if (n > 0) sheets[key] = n
        else {
            sheets -= key
            toasts.remove(key)?.close()
        }
    }

    /** Says what's done for [key]: over its sheet while one is up, else over the app. */
    fun show(key: String, text: String, error: Boolean = false) {
        val sheet = synchronized(lock) { if ((sheets[key] ?: 0) > 0) toasts(key) else null }
        if (sheet != null) sheet.trySend(Shown(text, error)) else app.show(text, error)
    }

    /** The Git button, for a thread whose folder git serves, unless the computer refused its git ([git] as collected). */
    fun offers(key: String, t: ThreadSummary, git: GitUi): Boolean =
        (t.git != null || t.branch != null) && git.unavailable[key]?.refused != true

    companion object {
        /** Whether the computer [key] is on serves [feature] (`diff_viewed`), from [ui] as collected. */
        fun serves(ui: UiState, key: String, feature: String): Boolean {
            val host = key.substringBefore(':')
            return ui.hosts.firstOrNull { it.hostId == host }?.features?.contains(feature) == true
        }

        /** How long Commit, Push and the rest wait for the computer: as long as the iPhone's slow wait. */
        private const val LONG_WAIT = 180_000L
    }

    private fun target(key: String) = GitTarget.Thread(key.substringAfter(':'))
    private fun host(key: String) = key.substringBefore(':')

    fun load(key: String) {
        loadStatus(key)
        loadBranches(key)
    }

    fun loadStatus(key: String) {
        scope.launch {
            try {
                val s = app.ask(host(key), GetGitStatus(target(key))).read<GitStatus>()
                _ui.update { it.copy(status = it.status + (key to s), unavailable = it.unavailable - key) }
            } catch (e: RequestFailed) {
                failed(key, e)
            }
        }
    }

    private fun loadBranches(key: String) {
        scope.launch {
            try {
                val b = app.ask(host(key), GetGitBranches(target(key))).read<GitBranches>()
                _ui.update { it.copy(branches = it.branches + (key to b)) }
            } catch (e: RequestFailed) {
                failed(key, e)
            }
        }
    }

    /**
     * Reading [key]'s git failed. Before anything of it came in, the sheet says why in place of its
     * spinners; once it shows something, a toast says so.
     */
    private fun failed(key: String, e: RequestFailed) {
        val text = e.message ?: "Couldn't read git."
        if (_ui.value.status[key] == null) {
            _ui.update { it.copy(unavailable = it.unavailable + (key to GitUnavailable(text, e.code == "bad_request"))) }
        } else {
            show(key, text, error = true)
        }
    }

    /** One changed file's diff; null when it couldn't be read (a toast says why). */
    suspend fun diff(key: String, path: String): GitDiff? = try {
        app.ask(host(key), GetGitDiff(target(key), path)).read<GitDiff>()
    } catch (e: RequestFailed) {
        show(key, e.message ?: "Couldn't load the diff.", error = true)
        null
    }

    fun commit(key: String, message: String, done: (Boolean) -> Unit = {}) =
        act(key, GitCommit(target(key), message), "Committed", done = done)

    fun push(key: String) = act(key, GitPush(target(key)), "Pushed")

    fun switchBranch(key: String, branch: String) =
        act(key, GitSwitch(target(key), branch), "On $branch", then = { loadBranches(key) })

    fun merge(key: String) = act(key, WorktreeMerge(key.substringAfter(':')), "Merged")

    /**
     * Removes the thread's worktree. When something would be lost the computer says what and
     * nothing happens: [confirm] gets its words; call again with [force] once the user agrees.
     */
    fun removeWorktree(key: String, deleteBranch: Boolean, force: Boolean, confirm: (String) -> Unit) {
        busy(key, true)
        scope.launch {
            try {
                app.tell(host(key), WorktreeRemove(key.substringAfter(':'), deleteBranch, force), timeoutMs = LONG_WAIT)
                show(key, "Removed the worktree")
                loadStatus(key)
            } catch (e: RequestFailed) {
                // The dialog is the sheet's state: opened on the main thread.
                if (e.code == "conflict" && !force) withContext(Dispatchers.Main) { confirm(e.message.orEmpty()) }
                else show(key, e.message.orEmpty(), error = true)
            } finally {
                busy(key, false)
            }
        }
    }

    /**
     * Ticks [path] viewed, or not: at once here; the computer keeps the mark with its diff and
     * answers with the folder's status.
     */
    fun setViewed(key: String, path: String, viewed: Boolean) {
        _ui.update { u ->
            val s = u.status[key] ?: return@update u
            val marked = s.viewed.filter { it != path } + if (viewed) listOf(path) else emptyList()
            u.copy(status = u.status + (key to s.copy(viewed = marked)))
        }
        scope.launch {
            try {
                val s = app.ask(host(key), SetViewed(target(key), path, viewed)).read<GitStatus>()
                _ui.update { it.copy(status = it.status + (key to s)) }
            } catch (e: RequestFailed) {
                show(key, e.message.orEmpty(), error = true)
                loadStatus(key)
            }
        }
    }

    /** Sends [message] with the sheet busy; says [said] when it went, the computer's words when not. */
    private fun act(key: String, message: ClientMessage, said: String, then: () -> Unit = {}, done: (Boolean) -> Unit = {}) {
        busy(key, true)
        scope.launch {
            val ok = try {
                // A commit's hooks or a big push take their time: the computer answers when it's done.
                app.tell(host(key), message, timeoutMs = LONG_WAIT)
                show(key, said)
                then()
                true
            } catch (e: RequestFailed) {
                show(key, e.message.orEmpty(), error = true)
                false
            }
            busy(key, false)
            // [done] changes the sheet's state (it clears the commit message): on the main thread.
            withContext(Dispatchers.Main) { done(ok) }
            loadStatus(key)
        }
    }

    /** A computer unpaired: what was read of its threads' git goes with it. */
    fun forget(hostId: String) = _ui.update { u ->
        fun <V> Map<String, V>.mine() = filterKeys { it.substringBefore(':') != hostId }
        u.copy(status = u.status.mine(), branches = u.branches.mine(), unavailable = u.unavailable.mine(), busy = u.busy.filterTo(mutableSetOf()) { it.substringBefore(':') != hostId })
    }

    /**
     * Sends a diff's comments to [key]'s agent, carried on when the sheet closes: [done] hears
     * whether it went (null) or why not, on the main thread.
     */
    fun sendComments(key: String, text: String, mode: String?, agent: String, done: (String?) -> Unit) {
        scope.launch {
            val failed = app.send(key, text, mode)
            withContext(Dispatchers.Main) {
                if (failed != null) show(key, failed, error = true) else app.show("Sent to $agent")
                done(failed)
            }
        }
    }

    private fun busy(key: String, on: Boolean) = _ui.update { it.copy(busy = if (on) it.busy + key else it.busy - key) }

}
