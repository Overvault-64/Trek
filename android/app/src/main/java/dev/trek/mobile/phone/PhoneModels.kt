package dev.trek.mobile.phone

import dev.trek.mobile.proto.ModelOption
import dev.trek.mobile.model.Prefs
import dev.trek.mobile.proto.AgentOption
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import okhttp3.OkHttpClient

/**
 * The models this phone calls itself, with the user's own keys and sign-ins: what's set up, and the
 * agents that come of it. Apple's on-device model has no counterpart here, and models downloaded to
 * the phone aren't built.
 */
class PhoneModels(prefs: Prefs, box: SealedBox, http: OkHttpClient, scope: CoroutineScope, /** The threads kept on this phone. */ val threads: PhoneStore) {
    private val _version = MutableStateFlow(0)
    /** Goes up when a key, a sign-in, a server or a list of models changes. */
    val version: StateFlow<Int> = _version.asStateFlow()
    private fun changed() = _version.update { it + 1 }

    val http = http.forProviders()
    val keys = PhoneKeys(box) { changed() }
    val lists = PhoneModelLists(prefs)
    val tools = PhoneTools(http)
    val servers = CustomServers(prefs, keys, lists) { changed() }
    val huggingFace = HuggingFace(box, keys, lists, this.http, scope)
    private val chatGPT = ChatGPTService(ChatGPTVault(box, prefs), this.http, scope, changed = ::planChanged)
    val accounts: ChatGPTAccounts = ChatGPTAccounts(chatGPT, prefs, lists) { changed() }

    private fun planChanged() {
        accounts.reload()
        changed()
    }

    /** A sign-in in the browser, by provider: it goes on, and says how it ended, when its page was drawn anew. */
    class SignIn(val busy: Boolean, val trouble: String? = null)
    private val _signIns = MutableStateFlow<Map<String, SignIn>>(emptyMap())
    val signIns: StateFlow<Map<String, SignIn>> = _signIns.asStateFlow()
    fun signIn(provider: String, now: SignIn?) = _signIns.update { if (now == null) it - provider else it + (provider to now) }

    fun agent(p: PhoneProviderInfo): AgentOption? {
        if (p.id == "anthropic") return PhoneAgents.anthropicAgent()
        val models = lists.models(p).ifEmpty { return null }
        return AgentOption(p.agentKey, p.name, models.first().id, models, p.id)
    }

    /** A server the user added, once it has a model to offer. */
    fun agent(s: CustomServer): AgentOption? {
        val models = servers.models(s).ifEmpty { return null }
        return AgentOption(s.agentKey, s.name, models.first().id, models, s.logo)
    }

    /**
     * Those set up now: the user's ChatGPT plan once they've signed in (they chose it, so it's the
     * default), then each provider with a key, in the desktop's order, and their own servers.
     */
    fun available(): List<AgentOption> =
        listOfNotNull(accounts.agent()) + PhoneCatalog.providers.filter { keys.has(it.id) }.mapNotNull(::agent) + servers.all().mapNotNull(::agent)

    /** What a server listed just now, kept: the model menu changes. */
    fun listed(s: CustomServer, models: List<ModelOption>) { lists.store(models, s.keyName); changed() }

    fun provider(agent: String): PhoneProvider? {
        if (agent == PhoneAgents.CHATGPT) {
            val a = chatGPT.vault.active() ?: return null
            return ResponsesProvider(a.id, chatGPT.endpoints.api + "/responses", http, limited = accounts::reached) { chatGPT.token(a.id, it) }
        }
        // Many of the user's own have no key.
        servers.ofAgent(agent)?.let { return OpenAIChatProvider(it.info, keys.key(it.keyName).orEmpty(), http) }
        val p = PhoneCatalog.providers.firstOrNull { it.agentKey == agent } ?: return null
        val key = keys.key(p.id) ?: return null
        return when {
            p.id == HuggingFace.ID -> OpenAIChatProvider(p, key, http) { huggingFace.token() }
            p.wire == PhoneProviderInfo.Wire.ANTHROPIC -> AnthropicProvider(key, http)
            else -> OpenAIChatProvider(p, key, http)
        }
    }

    /** Asks a provider about its key. A list that comes for a key replaced meanwhile isn't kept. */
    suspend fun check(p: PhoneProviderInfo): PhoneKeyCheck? {
        val key = try { if (p.id == HuggingFace.ID) huggingFace.token() else keys.key(p.id) } catch (e: PhoneProviderError) {
            return PhoneKeyCheck.Refused(e.message)
        } ?: return null
        return PhoneKeyCheck.run(p, key, http, lists) { keys.key(p.id) == key }.also { changed() }
    }

    /** Reads the lists that were never read or are hours old: true when one changed. */
    suspend fun refreshLists(): Boolean = coroutineScope {
        val plan = async { accounts.refreshModels() }
        val keyed = async { refreshMissing() }
        plan.await() or keyed.await()
    }

    private suspend fun refreshMissing(): Boolean {
        var read = false
        for (p in PhoneCatalog.providers) {
            if (p.wire != PhoneProviderInfo.Wire.OPENAI_CHAT || !keys.has(p.id) || lists.cached(p.id).isNotEmpty()) continue
            if ((check(p) as? PhoneKeyCheck.Works)?.models?.let { it > 0 } == true) read = true
        }
        // The user's own servers: what they serve changes as models are loaded there.
        for (id in servers.all().filter { lists.stale(it.keyName) }.map { it.id }) {
            // As it is now: its address and key may have changed while another was asked.
            val s = servers.server(id) ?: continue
            val found = CustomServerCheck.run(s.baseURL, keys.key(s.keyName).orEmpty(), http) as? CustomServerCheck.Works ?: continue
            if (servers.server(id) != s) continue
            if (found.models != lists.cached(s.keyName)) read = true
            lists.store(found.models, s.keyName)
        }
        return read
    }

    init { accounts.reload() }
}
