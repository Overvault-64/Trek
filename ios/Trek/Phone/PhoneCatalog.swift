import Foundation

/// The providers this phone calls with the user's own key: the cloud rows of the desktop's
/// `trek_core::catalog::DIRECT_PROVIDERS`, same ids, URLs and wires (`PhoneModelsTests` reads
/// catalog.rs to check), and the ones only the phone offers: Hugging Face's Inference Providers, and
/// the plans and accounts whose own terms let any app use them (docs/PHONE_STANDALONE.md,
/// "Subscription sign-ins"). Ollama, LM Studio and llama.cpp
/// are servers the user adds by address (`CustomServers`): none runs on the phone itself.
nonisolated struct PhoneProviderInfo: Identifiable, Hashable, Sendable {
    enum Wire: Sendable { case anthropic, openAIChat }

    var id: String
    var name: String
    var baseURL: String
    var wire: Wire
    /// What a key looks like, for the field's placeholder.
    var keyHint: String
    /// Where the user makes a key.
    var keysPage: String
    /// The models offered before the provider's own list has been read. Only Anthropic's: the
    /// others, as on the Mac (`default_models` is empty for them), offer what their list says.
    var starters: [ModelOption]
    /// Takes `stream_options.include_usage` (token counts at the end of a stream).
    var streamUsage: Bool = true
    /// One line under its name: what it's good for, or what pays for it.
    var blurb: String
    /// What a subscription there gives, where it's worth knowing before setting it up.
    var detail: String? = nil
    var pays: Pays = .key

    /// What pays for what's run on it.
    enum Pays: Sendable {
        /// An API account billed for what's used.
        case key
        /// A subscription, with the key it gives out for tools.
        case plan
        /// The user's account there, signed in to with the browser: its credits.
        case account
    }

    /// Signed in to with the browser, with nothing to copy.
    var signsIn: Bool { id == "openrouter" || SignIns.service(id) != nil }
    /// A key can be pasted. Kilo's tokens last minutes: there it's the sign-in or nothing.
    var takesKey: Bool { id != "kilo" }
    /// What the service calls what's pasted.
    var noun: String { id == HuggingFace.id ? "token" : "key" }
    /// Passes what's sent to the company that runs the model picked.
    var passesOn: Bool { ["openrouter", HuggingFace.id, "opencode-go", "kilo", "nanogpt"].contains(id) }

    var agentKey: String { "direct:\(id)" }

    /// The empty key field's words: what goes in it and what one looks like, where that says more
    /// ("API key (sk-…)"; "API key" where a key has no shape of its own).
    var keyPrompt: String {
        let word = id == HuggingFace.id ? "Access token" : "API key"
        return keyHint.isEmpty || keyHint.caseInsensitiveCompare(word) == .orderedSame ? word : "\(word) (\(keyHint))"
    }
}

nonisolated enum PhoneCatalog {
    static let reasoningEfforts = ["low", "medium", "high"]

    static let providers: [PhoneProviderInfo] = desktop + [huggingFace] + plans

    /// How Trek names itself to the services. Always itself: Kimi's terms end the membership of a
    /// tool that says it's another.
    static let userAgent = "Trek/\(Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? "1.0")"

    /// Those that are, or take, a subscription or an account's credits: what Settings lists first.
    static let subscriptions: [PhoneProviderInfo] = providers.filter { $0.pays != .key }
    static let keyed: [PhoneProviderInfo] = providers.filter { $0.pays == .key }

    static let huggingFace = PhoneProviderInfo(
        id: HuggingFace.id, name: "Hugging Face", baseURL: StandIn.url(HuggingFace.id, "https://router.huggingface.co/v1"), wire: .openAIChat,
        keyHint: "hf_…", keysPage: HuggingFace.tokensPage, starters: [],
        blurb: "Open models on your account's credits", detail: "PRO includes more credits each month.", pays: .account)

    /// Plans with a key of their own for other tools, and accounts signed in to with the browser.
    /// Each one's terms were read first (21 December 2026).
    static let plans: [PhoneProviderInfo] = [
        PhoneProviderInfo(id: "kimi-code", name: "Kimi Code", baseURL: StandIn.url("kimi-code", "https://api.kimi.ai/coding/v1"), wire: .openAIChat,
                          keyHint: "sk-kimi-…", keysPage: "https://www.kimi.ai/code/console",
                          // Its list isn't documented: these are the plan's, from its docs.
                          starters: [ModelOption(id: "k3.1-pro", label: "Kimi K3.1 Pro", efforts: kimiEfforts),
                                     ModelOption(id: "k3.1-pro-highspeed", label: "Kimi K3.1 Pro Highspeed", efforts: kimiEfforts),
                                     ModelOption(id: "kimi-for-coding", label: "Kimi K2.8 Preview", efforts: kimiEfforts),
                                     ModelOption(id: "kimi-for-coding-highspeed", label: "Kimi K2.7 Code Highspeed")],
                          blurb: "Your Kimi membership's coding usage",
                          detail: "For coding. The models you get depend on your membership.", pays: .plan),
        PhoneProviderInfo(id: "minimax", name: "MiniMax", baseURL: StandIn.url("minimax", "https://api.minimax.io/v1"), wire: .openAIChat,
                          keyHint: "", keysPage: "https://platform.minimax.io/console/plan",
                          starters: [ModelOption(id: "MiniMax-M4", label: "MiniMax M4")],
                          blurb: "Your MiniMax M Plan", detail: "Use the plan's own key, not a pay-as-you-go one.", pays: .plan),
        PhoneProviderInfo(id: "opencode-go", name: "OpenCode Go", baseURL: StandIn.url("opencode-go", "https://opencode.ai/inference/go/openai/v1"), wire: .openAIChat,
                          keyHint: "", keysPage: "https://opencode.ai/auth",
                          starters: [], blurb: "Coding models on your Go subscription", pays: .plan),
        PhoneProviderInfo(id: "ollama-cloud", name: "Ollama Cloud", baseURL: StandIn.url("ollama-cloud", "https://ollama.com/v1"), wire: .openAIChat,
                          keyHint: "", keysPage: "https://ollama.com/settings/keys",
                          starters: [], blurb: "Open models on your Ollama plan", pays: .plan),
        PhoneProviderInfo(id: "kilo", name: "Kilo", baseURL: StandIn.url("kilo", "https://ai-gateway.kilo.ai/api/v1"), wire: .openAIChat,
                          keyHint: "", keysPage: "https://uts.kiloapps.io/signin/apps",
                          starters: [], blurb: "Your Kilo credits, personal or your team's", pays: .account),
        PhoneProviderInfo(id: "nanogpt", name: "NanoGPT", baseURL: StandIn.url("nanogpt", "https://api.nano-gpt.com/api/v1"), wire: .openAIChat,
                          keyHint: "sk-nano-…", keysPage: "https://nano-gpt.com/api",
                          starters: [], blurb: "Pay as you go from a balance, with a cap if you like", pays: .account),
    ]
    private static let kimiEfforts = ["low", "high", "max"]

    static let desktop: [PhoneProviderInfo] = [
        PhoneProviderInfo(id: "anthropic", name: "Anthropic API", baseURL: "https://api.anthropic.com", wire: .anthropic,
                          keyHint: "sk-ant-…", keysPage: "https://console.anthropic.com/settings/keys",
                          starters: PhoneAgents.anthropicAgent().models, blurb: "Claude: Opus, Sonnet, Haiku and Fable",
                          detail: "Claude Max, Ultra and Team plans include monthly API credits."),
        PhoneProviderInfo(id: "openai", name: "OpenAI API", baseURL: "https://api.openai.com/v1", wire: .openAIChat,
                          keyHint: "sk-…", keysPage: "https://platform.openai.com/api-keys",
                          starters: [],
                          blurb: "GPT models on your OpenAI account"),
        PhoneProviderInfo(id: "google", name: "Google Gemini API", baseURL: "https://generativelanguage.googleapis.com/v1beta/openai", wire: .openAIChat,
                          keyHint: "AIza…", keysPage: "https://aistudio.google.com/apikey",
                          starters: [],
                          blurb: "Gemini, with a key from Google AI Studio",
                          detail: "Google AI Pro and Ultra include credits for the API."),
        PhoneProviderInfo(id: "openrouter", name: "OpenRouter", baseURL: "https://openrouter.ai/api/v1", wire: .openAIChat,
                          keyHint: "sk-or-…", keysPage: "https://openrouter.ai/settings/keys",
                          starters: [], blurb: "Hundreds of models from many labs, on one account", pays: .account),
        PhoneProviderInfo(id: "deepseek", name: "DeepSeek", baseURL: "https://api.deepseek.com/v1", wire: .openAIChat,
                          keyHint: "sk-…", keysPage: "https://platform.deepseek.com/api_keys",
                          starters: [],
                          blurb: "DeepSeek's chat and reasoning models"),
        PhoneProviderInfo(id: "xai", name: "xAI", baseURL: "https://api.x.ai/v1", wire: .openAIChat,
                          keyHint: "xai-…", keysPage: "https://console.x.ai",
                          starters: [], blurb: "Grok, with an xAI API key"),
        PhoneProviderInfo(id: "mistral", name: "Mistral", baseURL: "https://api.mistral.ai/v1", wire: .openAIChat,
                          keyHint: "API key", keysPage: "https://console.mistral.ai/api-keys",
                          starters: [],
                          streamUsage: false, blurb: "Mistral's models, on your account",
                          detail: "Pro and Team plans include API usage each month.", pays: .plan),
        PhoneProviderInfo(id: "groq", name: "Groq", baseURL: "https://api.groq.com/openai/v1", wire: .openAIChat,
                          keyHint: "gsk_…", keysPage: "https://console.groq.com/keys",
                          starters: [],
                          blurb: "Open models, answered very fast"),
    ]

    static func provider(_ id: String) -> PhoneProviderInfo? { providers.first { $0.id == id } }

    /// The provider an agent key (`direct:openai`, or an account of it, `direct:openai#…`) names.
    static func provider(agent: String) -> PhoneProviderInfo? {
        guard agent.hasPrefix("direct:") else { return nil }
        return provider(AccountKey.base(String(agent.dropFirst(7)))) ?? CustomServers.server(agent: agent)?.info
    }

    // MARK: Model lists

    /// A provider's `/models` answer as the model picker lists it: chat models only, named as the
    /// provider names them (`parse_direct_models`), a model whose list says it takes no tools left
    /// in (the phone's chats work without them), OpenAI's and Google's non-chat models left out.
    static func models(from data: Data, provider: String) -> [ModelOption] {
        guard let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else { return [] }
        let items = (obj["data"] as? [[String: Any]]) ?? (obj["models"] as? [[String: Any]]) ?? []
        var out: [ModelOption] = []
        var seen = Set<String>()
        for m in items {
            guard let raw = (m["id"] as? String) ?? (m["name"] as? String) else { continue }
            let id = raw.hasPrefix("models/") ? String(raw.dropFirst(7)) : raw
            guard isChat(id, provider: provider), writesText(m, id: id), !id.hasSuffix(":batch"),
                  seen.insert(id).inserted else { continue }
            // Kimi's plan and MiniMax's, by the names their docs give.
            if let known = Self.provider(provider)?.starters.first(where: { $0.id == id }), provider != "anthropic" {
                out.append(known)
                continue
            }
            let named = ["openrouter", "kilo", "nanogpt", "opencode-go"].contains(provider)
            var name = (m["display_name"] as? String) ?? (named ? m["name"] as? String : nil) ?? plainName(id, provider: provider)
            if name.hasPrefix("models/") { name = String(name.dropFirst(7)) }
            if name.trimmingCharacters(in: .whitespaces).isEmpty { name = id }
            out.append(ModelOption(id: id, label: name, efforts: efforts(id, provider: provider, entry: m)))
        }
        // Newest first where the list says when (OpenAI, OpenRouter: `created`), as the Mac sorts.
        if items.contains(where: { $0["created"] != nil }) {
            let created = Dictionary(items.compactMap { m -> (String, Double)? in
                guard let id = m["id"] as? String else { return nil }
                return (id, (m["created"] as? Double) ?? Double((m["created"] as? Int) ?? 0))
            }, uniquingKeysWith: { a, _ in a })
            out.sort { (created[$0.id] ?? 0) > (created[$1.id] ?? 0) }
        }
        return out
    }

    /// A model its list doesn't name: from its id; on the user's own server, or a list of
    /// repositories, the id itself without its folder (it's how they know it).
    static func plainName(_ id: String, provider: String) -> String {
        guard provider == HuggingFace.id || provider.hasPrefix(CustomServers.prefix) else { return ModelNaming.display(id) }
        let last = id.split(whereSeparator: { $0 == "/" || $0 == "\\" }).last.map(String.init) ?? id
        return last.hasSuffix(".gguf") ? String(last.dropLast(5)) : last
    }

    /// A model whose list says it answers in text only (OpenRouter's `output_modalities`): its
    /// image, audio and video makers left out, its own routers (`openrouter/auto`) kept.
    static func writesText(_ entry: [String: Any], id: String) -> Bool {
        // OpenCode's list has its embedding and decision models in it.
        if let type = entry["type"] as? String, type != "chat", type != "model" { return false }
        guard let out = (entry["architecture"] as? [String: Any])?["output_modalities"] as? [String] else { return true }
        return out == ["text"] || (id.hasPrefix("openrouter/") && out.contains("text"))
    }

    /// Not embeddings, speech, images, moderation or realtime: what a chat can't use.
    static func isChat(_ id: String, provider: String) -> Bool {
        let l = id.lowercased()
        let never = ["embed", "tts", "whisper", "transcribe", "dall-e", "image", "moderation", "realtime", "audio",
                     "search-preview", "computer-use", "babbage", "davinci", "rerank", "guard", "veo", "imagen", "aqa", "ocr"]
        if never.contains(where: l.contains) { return false }
        switch provider {
        case "openai": return l.hasPrefix("gpt-") || l.hasPrefix("o1") || l.hasPrefix("o3") || l.hasPrefix("o4") || l.hasPrefix("chatgpt-")
        case "google": return l.hasPrefix("gemini") || l.hasPrefix("gemma")
        case "xai": return l.hasPrefix("grok")
        case "minimax": return !["speech", "video", "hailuo", "music"].contains(where: l.contains)
        default: return true
        }
    }

    /// The efforts a model takes, where its provider says (OpenRouter) or its family is known to.
    static func efforts(_ id: String, provider: String, entry: [String: Any]) -> [String]? {
        if provider == "openrouter" || provider == "kilo" {
            let params = entry["supported_parameters"] as? [String] ?? []
            guard params.contains("reasoning") || params.contains("include_reasoning") else { return nil }
            let options = (entry["opencode"] as? [String: Any])?["reasoning_options"] as? [[String: Any]]
            let listed = (entry["reasoning"] as? [String: Any])?["supported_efforts"] as? [String]
                ?? options?.first { $0["type"] as? String == "effort" }?["values"] as? [String]
            // Faster to smarter, whatever order the list gives them in.
            let order = ["minimal", "low", "medium", "high", "xhigh"]
            let known = order.filter { (listed ?? reasoningEfforts).contains($0) }
            return known.isEmpty ? reasoningEfforts : known
        }
        if [HuggingFace.id, "nanogpt", "opencode-go"].contains(provider) {
            let said = provider == "opencode-go" ? (entry["capabilities"] as? [String: Any])?["reasoning"] : entry["reasoning"]
            let listed = (said as? [String: Any]).flatMap { $0["supported_efforts"] ?? $0["effort"] } as? [String] ?? []
            let known = ["minimal", "low", "medium", "high", "xhigh", "max"].filter(listed.contains)
            return known.isEmpty ? nil : known
        }
        if provider == "openai" {
            let l = id.lowercased()
            if l.hasPrefix("gpt-5") || l.hasPrefix("o1") || l.hasPrefix("o3") || l.hasPrefix("o4") {
                return l.contains("chat") ? nil : reasoningEfforts
            }
        }
        if provider == "google", id.lowercased().hasPrefix("gemini-2.5") || id.lowercased().hasPrefix("gemini-3") {
            return reasoningEfforts
        }
        return nil
    }
}

/// Each account's models as its provider's list last said, kept between launches
/// (`cache_direct_models`) under the account's name.
nonisolated enum PhoneModelLists {
    private static var defaults: UserDefaults { .standard }
    private static func key(_ provider: String) -> String { "phoneModels.\(provider)" }
    private static func stampKey(_ provider: String) -> String { "phoneModels.\(provider).at" }

    static func cached(_ provider: String) -> [ModelOption] {
        guard let data = defaults.data(forKey: key(provider)) else { return [] }
        return (try? JSONDecoder().decode([ModelOption].self, from: data)) ?? []
    }

    static func store(_ models: [ModelOption], for provider: String) {
        guard let data = try? JSONEncoder().encode(models) else { return }
        defaults.set(data, forKey: key(provider))
        defaults.set(Date().timeIntervalSince1970, forKey: stampKey(provider))
    }

    static func forget(_ provider: String) {
        defaults.removeObject(forKey: key(provider))
        defaults.removeObject(forKey: stampKey(provider))
    }

    /// Read more than six hours ago (or never): worth asking again.
    static func stale(_ provider: String, now: Date = Date()) -> Bool {
        let at = defaults.double(forKey: stampKey(provider))
        return at == 0 || now.timeIntervalSince1970 - at > 6 * 3600
    }

    /// Reads the list of each provider with a key whose list was never read (a key that came
    /// from another device through iCloud Keychain): true when one was.
    static func refreshMissing(session: URLSession = .accounts) async -> Bool {
        var read = false
        for a in PhoneAccount.all() where !a.ended && cached(a.name).isEmpty {
            guard let p = PhoneCatalog.provider(a.provider), p.wire == .openAIChat,
                  let key = try? await SignInTokens.shared.token(a.name, session: session) else { continue }
            if case .works(let n) = await PhoneKeyCheck.run(p, key: key, for: a.name, session: session), n > 0 { read = true }
        }
        // The user's own servers: what they serve changes as models are loaded there.
        for id in CustomServers.all().filter({ stale($0.keyName) }).map(\.id) {
            // As it is now: its address and key may have changed while another was asked.
            guard let s = CustomServers.server(id) else { continue }
            guard case .works(let models) = await CustomServerCheck.run(s.baseURL, key: PhoneKeys.key(s.keyName) ?? "", session: session),
                  CustomServers.server(s.id) == s else { continue }
            if models != cached(s.keyName) { read = true }
            store(models, for: s.keyName)
        }
        return read
    }

    /// The models to offer: the provider's list where it has been read, else the starters.
    static func models(for p: PhoneProviderInfo, account: String? = nil) -> [ModelOption] {
        let listed = cached(account ?? p.id)
        return listed.isEmpty ? p.starters : listed
    }
}
