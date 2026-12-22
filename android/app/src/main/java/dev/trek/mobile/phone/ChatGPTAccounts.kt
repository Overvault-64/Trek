package dev.trek.mobile.phone

import dev.trek.mobile.model.Prefs
import dev.trek.mobile.net.LoopbackSignIn
import dev.trek.mobile.net.RequestFailed
import dev.trek.mobile.net.SignInBrowser
import dev.trek.mobile.proto.AgentOption
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update

/** The ChatGPT accounts on this phone as the screens show them. */
data class ChatGPTState(
    val all: List<ChatGPTAccount> = emptyList(),
    val active: ChatGPTAccount? = null,
    /** The one Continue with ChatGPT signs in to again. */
    val last: ChatGPTAccount? = null,
    val signingIn: Boolean = false,
    /** Account ids whose sign-out is under way. */
    val leaving: Set<String> = emptySet(),
    val readingModels: Boolean = false,
    /** What went wrong last, or what the user should know (a sign-out OpenAI didn't confirm). */
    val note: String? = null,
    /** OpenAI said the plan's limit was reached; gone with the next answer, or another account. */
    val limited: Boolean = false,
    /** The first sign-in with plan use on: said once, ever. */
    val welcoming: Boolean = false,
) {
    fun label(a: ChatGPTAccount): String = a.label(all)
    /** Accounts with a session, then those kept to sign in to again. */
    val signedIn: List<ChatGPTAccount> get() = all.filter { it.signedIn }
    /** With nobody signed in, Continue with ChatGPT is the last one's way back. */
    val others: List<ChatGPTAccount> get() = all.filter { !it.signedIn && (signedIn.isNotEmpty() || it.id != last?.id) }
}

/** What the user does with their ChatGPT accounts. The tokens stay in [ChatGPTService]. */
class ChatGPTAccounts(
    private val service: ChatGPTService, private val prefs: Prefs, private val lists: PhoneModelLists,
    /** The phone's agents changed: its host lists them again. */
    private val changed: () -> Unit,
) {
    private val vault get() = service.vault
    private val _state = MutableStateFlow(ChatGPTState())
    val state: StateFlow<ChatGPTState> = _state.asStateFlow()

    fun reload() {
        val all = vault.accounts()
        val active = vault.active()
        val last = vault.last()
        _state.update { it.copy(all = all, active = active, last = last) }
    }

    private fun announce() { reload(); changed() }
    fun clearNote() = _state.update { it.copy(note = null) }
    fun welcomed() = _state.update { it.copy(welcoming = false) }
    fun reached(limit: Boolean) = _state.update { it.copy(limited = limit) }

    /** Signs in to `account` again, or (null) adds one. `consent`: the user is turning plan use on. */
    suspend fun signIn(account: ChatGPTAccount?, browser: SignInBrowser, consent: Boolean = false) {
        if (!claim { it.copy(signingIn = true, note = null).takeIf { _ -> !it.signingIn } }) return
        // A client id kept from a sign-in that didn't finish gets one more try. If that one ends without
        // a sign-in too, the next registers anew rather than hold the user to it.
        val held = if (account == null) vault.pending else null
        var signedIn = false
        try {
            val host = vault.hostID() ?: throw PhoneProviderError("This phone didn't keep the sign-in. Try again.")
            val attempt = ChatGPTSignIn(account, vault.pending, host, consent)
            // Closed by the user: nothing to say.
            val callback = LoopbackSignIn.run(browser, ChatGPTSignIn.CALLBACK_PATH, attempt.state) { attempt.url(service.endpoints, it) } ?: return
            val done = service.finish(attempt, callback)
            signedIn = true
            _state.update { it.copy(limited = false) }
            reload()
            readModels(done)
            announce()
            if (done.usesPlan && prefs.string(WELCOMED) == null) {
                prefs.set(WELCOMED, "true")
                _state.update { it.copy(welcoming = true) }
            }
        } catch (_: ChatGPTSignIn.Declined) {
            say("ChatGPT wasn't connected: the request was declined.")
        } catch (e: PhoneProviderError) {
            say(e.message)
        } catch (e: RequestFailed) {
            say(e.message)
        } finally {
            if (held != null && !signedIn && vault.pending == held) vault.pending = null
            _state.update { it.copy(signingIn = false) }
        }
    }

    private fun say(words: String?) = _state.update { it.copy(note = words) }

    /** Changes the state in one step, when `change` allows it (null: not now). */
    private fun claim(change: (ChatGPTState) -> ChatGPTState?): Boolean {
        while (true) {
            val was = _state.value
            if (_state.compareAndSet(was, change(was) ?: return false)) return true
        }
    }

    /** Turns run on this account from now on. */
    suspend fun use(a: ChatGPTAccount) {
        if (!a.ready) return
        vault.setActive(a.id)
        reached(false)
        announce()
        readModels(a)
    }

    suspend fun signOut(a: ChatGPTAccount) {
        if (!claim { if (a.id in it.leaving) null else it.copy(leaving = it.leaving + a.id, note = null) }) return
        try {
            val confirmed = service.signOut(a.id)
            lists.forget(list(a.id))
            reached(false)
            announce()
            if (!confirmed) say("Signed out on this ${ThisDevice.NOUN}. ChatGPT couldn't be told, so also disconnect Trek in ChatGPT's settings.")
        } finally {
            _state.update { it.copy(leaving = it.leaving - a.id) }
        }
    }

    /** A signed-out account off the list. Its client id goes with it. */
    fun forget(a: ChatGPTAccount) {
        if (a.signedIn) return
        vault.forget(a.id)
        reload()
    }

    suspend fun readModels(a: ChatGPTAccount) {
        if (!a.ready) return
        _state.update { it.copy(readingModels = true) }
        try {
            val models = service.models(a.id)
            if (models.isEmpty()) say("ChatGPT listed no models for this account.")
            else { lists.store(models, list(a.id)); announce() }
        } catch (e: PhoneProviderError) {
            reload()
            // Said on ChatGPT's own page, where signing in again is right there.
            val ended = _state.value.all.any { it.id == a.id && !it.signedIn }
            say(if (ended) "The sign-in to ${_state.value.label(a)} has ended. Sign in to it again." else e.message)
        } finally {
            _state.update { it.copy(readingModels = false) }
        }
    }

    /** The active account's models, read again when they were never read or are hours old: true when they changed. */
    suspend fun refreshModels(): Boolean {
        val a = vault.active() ?: return false
        if (!lists.stale(list(a.id))) return false
        val models = try { service.models(a.id) } catch (_: PhoneProviderError) { return false }
        if (models.isEmpty()) return false
        val changed = models != lists.cached(list(a.id))
        lists.store(models, list(a.id))
        return changed
    }

    fun agent(): AgentOption? {
        val a = vault.active() ?: return null
        val models = lists.cached(list(a.id)).ifEmpty { return null }
        return AgentOption(PhoneAgents.CHATGPT, "ChatGPT", models.first().id, models, "openai")
    }

    companion object {
        private const val WELCOMED = "chatgpt.welcomed"
        /** The name an account's model list is kept under. */
        fun list(id: String) = "chatgpt:$id"
    }
}
