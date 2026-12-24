package dev.trek.mobile.phone

import dev.trek.mobile.model.ModelNaming
import dev.trek.mobile.model.Prefs
import dev.trek.mobile.proto.AgentOption
import dev.trek.mobile.proto.ModelOption
import dev.trek.mobile.proto.wireJson
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.JsonObject

/**
 * A provider this phone calls with the user's own key: the cloud rows of the desktop's
 * `trek_core::catalog::DIRECT_PROVIDERS`, same ids, addresses and wires, and Hugging Face's
 * Inference Providers. Ollama, LM Studio and llama.cpp are servers the user adds by address
 * ([CustomServers]).
 */
data class PhoneProviderInfo(
    val id: String,
    val name: String,
    val baseURL: String,
    /** What a key looks like, for the field's placeholder. */
    val keyHint: String,
    /** Where the user makes a key. */
    val keysPage: String,
    /** One line under its name: what it's good for, or what pays for it. */
    val blurb: String,
    val wire: Wire = Wire.OPENAI_CHAT,
    /** The models offered before the provider's own list has been read. Only Anthropic's, as on the desktop. */
    val starters: List<ModelOption> = emptyList(),
    /** Takes `stream_options.include_usage` (token counts at the end of a stream). */
    val streamUsage: Boolean = true,
) {
    enum class Wire { ANTHROPIC, OPENAI_CHAT }

    val agentKey: String get() = "direct:$id"

    /** The empty key field's words: what goes in it and what one looks like, where that says more. */
    val keyPrompt: String
        get() {
            val word = if (id == HuggingFace.ID) "Access token" else "API key"
            return if (keyHint.isEmpty() || keyHint.equals(word, ignoreCase = true)) word else "$word ($keyHint)"
        }
}

object PhoneCatalog {
    val REASONING_EFFORTS = listOf("low", "medium", "high")

    val huggingFace = PhoneProviderInfo(
        HuggingFace.ID, "Hugging Face", "https://router.huggingface.co/v1", "hf_…", HuggingFace.TOKENS_PAGE,
        "Open models in the cloud, on your Hugging Face account",
    )

    val desktop: List<PhoneProviderInfo> = listOf(
        PhoneProviderInfo(
            "anthropic", "Anthropic API", "https://api.anthropic.com", "sk-ant-…", "https://console.anthropic.com/settings/keys",
            "Claude: Opus, Sonnet, Haiku and Fable", PhoneProviderInfo.Wire.ANTHROPIC, PhoneAgents.anthropicAgent().models,
        ),
        PhoneProviderInfo("openai", "OpenAI API", "https://api.openai.com/v1", "sk-…", "https://platform.openai.com/api-keys", "GPT models on your OpenAI account"),
        PhoneProviderInfo(
            "google", "Google Gemini API", "https://generativelanguage.googleapis.com/v1beta/openai", "AIza…", "https://aistudio.google.com/apikey",
            "Gemini, with a key from Google AI Studio",
        ),
        PhoneProviderInfo("openrouter", "OpenRouter", "https://openrouter.ai/api/v1", "sk-or-…", "https://openrouter.ai/settings/keys", "Hundreds of models on one account"),
        PhoneProviderInfo("deepseek", "DeepSeek", "https://api.deepseek.com/v1", "sk-…", "https://platform.deepseek.com/api_keys", "DeepSeek's chat and reasoning models"),
        PhoneProviderInfo("xai", "xAI", "https://api.x.ai/v1", "xai-…", "https://console.x.ai", "Grok, with an xAI API key"),
        PhoneProviderInfo(
            "mistral", "Mistral", "https://api.mistral.ai/v1", "API key", "https://console.mistral.ai/api-keys",
            "A Le Chat Pro plan's API allowance covers its use", streamUsage = false,
        ),
        PhoneProviderInfo("groq", "Groq", "https://api.groq.com/openai/v1", "gsk_…", "https://console.groq.com/keys", "Open models, answered very fast"),
    )

    val providers: List<PhoneProviderInfo> = desktop + huggingFace

    fun provider(id: String): PhoneProviderInfo? = providers.firstOrNull { it.id == id }

    // Model lists

    /**
     * A provider's `/models` answer as the model picker lists it: chat models only, named as the
     * provider names them (`parse_direct_models`).
     */
    fun models(body: String, provider: String): List<ModelOption> {
        val o = parseObject(body) ?: return emptyList()
        val items = o.objects("data") ?: o.objects("models") ?: return emptyList()
        val seen = mutableSetOf<String>()
        val out = items.mapNotNull { m ->
            val id = (m.text("id") ?: m.text("name") ?: return@mapNotNull null).removePrefix("models/")
            if (!isChat(id, provider) || !writesText(m, id) || id.endsWith(":batch") || !seen.add(id)) return@mapNotNull null
            val name = m.text("display_name") ?: m.text("name").takeIf { provider == "openrouter" } ?: plainName(id, provider)
            ModelOption(id, name.removePrefix("models/").ifBlank { id }, efforts(id, provider, m).orEmpty())
        }
        // Newest first where the list says when (OpenAI, OpenRouter: `created`), as the desktop sorts.
        if (items.none { "created" in it }) return out
        val created = items.asReversed().associate { it.text("id").orEmpty() to (it.number("created") ?: 0.0) }
        return out.sortedByDescending { created[it.id] ?: 0.0 }
    }

    /**
     * A model its list doesn't name: from its id; on the user's own server, or a list of
     * repositories, the id itself without its folder (it's how they know it).
     */
    private fun plainName(id: String, provider: String): String =
        if (provider != HuggingFace.ID && !provider.startsWith(CustomServers.PREFIX)) ModelNaming.display(id)
        else (id.split('/', '\\').lastOrNull { it.isNotEmpty() } ?: id).removeSuffix(".gguf")

    /** Answers in text only (OpenRouter's `output_modalities`): image, audio and video makers left out, its own routers kept. */
    private fun writesText(entry: JsonObject, id: String): Boolean {
        val out = entry.obj("architecture")?.texts("output_modalities") ?: return true
        return out == listOf("text") || (id.startsWith("openrouter/") && "text" in out)
    }

    private val NEVER = listOf(
        "embed", "tts", "whisper", "transcribe", "dall-e", "image", "moderation", "realtime", "audio",
        "search-preview", "computer-use", "babbage", "davinci", "rerank", "guard", "veo", "imagen", "aqa", "ocr",
    )

    /** Not embeddings, speech, images, moderation or realtime: what a chat can't use. */
    private fun isChat(id: String, provider: String): Boolean {
        val l = id.lowercase()
        if (NEVER.any { it in l }) return false
        return when (provider) {
            "openai" -> listOf("gpt-", "o1", "o3", "o4", "chatgpt-").any(l::startsWith)
            "google" -> l.startsWith("gemini") || l.startsWith("gemma")
            "xai" -> l.startsWith("grok")
            else -> true
        }
    }

    /** The efforts a model takes, where its provider says or its family is known to. */
    private fun efforts(id: String, provider: String, entry: JsonObject): List<String>? {
        val l = id.lowercase()
        val listed = entry.obj("reasoning")?.texts("supported_efforts")
        return when (provider) {
            "openrouter" -> {
                val params = entry.texts("supported_parameters").orEmpty()
                if ("reasoning" !in params && "include_reasoning" !in params) null
                // Faster to smarter, whatever order the list gives them in.
                else listOf("minimal", "low", "medium", "high", "xhigh").filter { it in (listed ?: REASONING_EFFORTS) }.ifEmpty { REASONING_EFFORTS }
            }
            HuggingFace.ID -> ALL_EFFORTS.filter { it in listed.orEmpty() }.ifEmpty { null }
            "openai" -> REASONING_EFFORTS.takeIf { listOf("gpt-5", "o1", "o3", "o4").any(l::startsWith) && "chat" !in l }
            "google" -> REASONING_EFFORTS.takeIf { l.startsWith("gemini-2.5") || l.startsWith("gemini-3") }
            else -> null
        }
    }

    val ALL_EFFORTS = listOf("minimal", "low", "medium", "high", "xhigh", "max")
}

/** Each provider's models as its own list last said, kept between launches (`cache_direct_models`). */
class PhoneModelLists(private val prefs: Prefs, private val now: () -> Long = System::currentTimeMillis) {
    private fun key(provider: String) = "models.$provider"

    fun cached(provider: String): List<ModelOption> =
        prefs.string(key(provider))?.let { runCatching { wireJson.decodeFromString<List<ModelOption>>(it) }.getOrNull() }.orEmpty()

    fun store(models: List<ModelOption>, provider: String) {
        prefs.set(key(provider), wireJson.encodeToString(models))
        prefs.set(key(provider) + ".at", now().toString())
    }

    fun forget(provider: String) {
        prefs.set(key(provider), null)
        prefs.set(key(provider) + ".at", null)
    }

    /** Read more than six hours ago (or never): worth asking again. */
    fun stale(provider: String): Boolean {
        val at = prefs.string(key(provider) + ".at")?.toLongOrNull() ?: return true
        return now() - at > 6 * 3_600_000L
    }

    /** The models to offer: the provider's list where it has been read, else the starters. */
    fun models(p: PhoneProviderInfo): List<ModelOption> = cached(p.id).ifEmpty { p.starters }
}

/** The agents this phone offers, as the new-thread screen and the model picker list them. */
object PhoneAgents {
    const val ANTHROPIC = "direct:anthropic"
    /** Turns on the user's ChatGPT plan. Not `direct:openai`, which is the API with a key: another wire, another bill, another consent. */
    const val CHATGPT = "phone:chatgpt"

    val CLAUDE_EFFORTS = listOf("low", "medium", "high", "xhigh", "max")

    fun anthropicAgent() = AgentOption(
        ANTHROPIC, "Anthropic API", "claude-opus-5-5",
        listOf(
            ModelOption("claude-opus-5-5", "Opus 5.5", CLAUDE_EFFORTS),
            ModelOption("claude-sonnet-5-5", "Sonnet 5.5", CLAUDE_EFFORTS),
            ModelOption("claude-haiku-5-5", "Haiku 5.5", CLAUDE_EFFORTS),
            ModelOption("claude-fable-5-2", "Fable 5.2", CLAUDE_EFFORTS),
        ),
        logo = "anthropic",
    )
}
