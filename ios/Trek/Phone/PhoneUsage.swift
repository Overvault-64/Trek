import Foundation

/// How much of an account is used, as its service says it.
nonisolated struct AccountUsage: Equatable, Sendable {
    /// Windows with a limit (5 hours, a week), as the computer's Usage shows an agent's.
    var limits: [UsageLimit] = []
    /// Money left or spent, in words.
    var lines: [String] = []
    /// Nothing more runs on it now.
    var out = false
    /// When it does again, where the service says.
    var resets: Date?

    var isEmpty: Bool { limits.isEmpty && lines.isEmpty }
}

/// Reading an account's usage from the services that tell it (each one's documented endpoint),
/// and the page where the user manages it for the ones that don't.
nonisolated enum PhoneUsage {
    /// Where the service shows and manages usage.
    static func page(_ provider: String) -> URL? {
        let s: String? = switch provider {
        case "anthropic": "https://platform.claude.com/usage"
        case "openai": "https://platform.openai.com/usage"
        case "google": "https://aistudio.google.com/usage"
        case "openrouter": "https://openrouter.ai/activity"
        case "deepseek": "https://platform.deepseek.com/usage"
        case "xai": "https://console.x.ai"
        case "mistral": "https://console.mistral.ai/usage"
        case "groq": "https://console.groq.com/dashboard/usage"
        case HuggingFace.id: HuggingFace.usage.absoluteString
        case "kimi-code": "https://www.kimi.ai/code/console"
        case "minimax": "https://platform.minimax.io/console/usage"
        case "opencode-go": "https://opencode.ai/auth"
        case "ollama-cloud": "https://ollama.com/settings"
        case "kilo": "https://app.kilo.ai/usage"
        case "nanogpt": "https://nano-gpt.com/usage"
        default: nil
        }
        return s.flatMap(URL.init(string:))
    }

    /// The services that say how much is used.
    static let told: Set<String> = ["openrouter", "deepseek", "minimax", "opencode-go", "ollama-cloud", "kilo", "nanogpt"]

    private static func address(_ provider: String) -> (url: String, method: String)? {
        switch provider {
        case "openrouter": ("https://openrouter.ai/api/v1/key", "GET")
        case "deepseek": ("https://api.deepseek.com/user/balance", "GET")
        case "minimax": ("https://api.minimax.io/backend/account/token_plan/remains_percent", "GET")
        case "opencode-go": ("https://opencode.ai/inference/go/v1/usage", "GET")
        case "ollama-cloud": ("https://ollama.com/api/balance", "GET")
        case "kilo": ("https://ai-gateway.kilo.ai/api/v1/profile", "GET")
        case "nanogpt": ("https://api.nano-gpt.com/api/check-balance", "POST")
        default: nil
        }
    }

    /// Asks the service how much of the account `token` is for is used.
    static func request(_ provider: String, token: String) -> URLRequest? {
        guard let at = address(provider), let url = URL(string: StandIn.url(provider, at.url)) else { return nil }
        var req = URLRequest(url: url, timeoutInterval: 15)
        req.httpMethod = at.method
        req.cachePolicy = .reloadIgnoringLocalCacheData
        req.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        req.setValue(PhoneCatalog.userAgent, forHTTPHeaderField: "User-Agent")
        return req
    }

    /// The account's usage now; nil when its service says nothing, or couldn't be asked.
    static func read(_ account: String, session: URLSession = .accounts) async -> AccountUsage? {
        let provider = AccountKey.base(account)
        guard told.contains(provider) else { return nil }
        let token = provider == "kilo" ? try? await SignInTokens.shared.profile(account, session: session)
            : try? await SignInTokens.shared.token(account, session: session)
        guard let token, !token.isEmpty, let req = request(provider, token: token),
              let (data, response) = try? await session.data(for: req, delegate: StayPut()),
              (response as? HTTPURLResponse)?.statusCode == 200 else { return nil }
        return parse(data, provider: provider)
    }

    // MARK: Each service's answer

    static func parse(_ data: Data, provider: String) -> AccountUsage? {
        guard let o = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] else { return nil }
        let u: AccountUsage? = switch provider {
        case "openrouter": openRouter(o["data"] as? [String: Any] ?? [:])
        case "deepseek": deepSeek(o)
        case "minimax": miniMax(o)
        case "opencode-go": openCodeGo(o["usage"] as? [String: Any] ?? [:])
        case "ollama-cloud": ollama(o)
        case "kilo": kilo(o["balance"] as? [String: Any] ?? [:])
        case "nanogpt": nanoGPT(o)
        default: nil
        }
        return u.flatMap { $0.isEmpty ? nil : $0 }
    }

    private static func number(_ v: Any?) -> Double? {
        (v as? NSNumber)?.doubleValue ?? (v as? String).flatMap { Double($0.replacingOccurrences(of: "%", with: "")) }
    }

    static func money(_ v: Double, _ currency: String = "USD") -> String {
        v.formatted(.currency(code: currency).locale(Locale(identifier: "en_US")))
    }

    private static func date(_ v: Any?) -> Date? {
        guard let s = v as? String else { return nil }
        return (try? Date(s, strategy: Date.ISO8601FormatStyle(includingFractionalSeconds: true))) ?? (try? Date(s, strategy: .iso8601))
    }

    private static func ms(_ d: Date?) -> Int64? { d.map { Int64($0.timeIntervalSince1970 * 1000) } }

    /// A window's limit, and when it lets go if it's the one that's used up.
    private static func add(_ u: inout AccountUsage, _ label: String, _ percent: Double, _ resets: Date?, spent: Bool, window: String? = nil) {
        u.limits.append(UsageLimit(label: label, percent: min(max(percent, 0), 100), resetsAt: ms(resets), window: window))
        guard spent else { return }
        u.out = true
        if let resets { u.resets = max(u.resets ?? .distantPast, resets) }
    }

    /// Credits a key has used, and what's left of the cap put on it, if one was.
    private static func openRouter(_ d: [String: Any]) -> AccountUsage {
        var u = AccountUsage()
        if let month = number(d["usage_monthly"]) { u.lines.append("\(money(month)) used this month") }
        if let limit = number(d["limit"]), limit > 0, let left = number(d["limit_remaining"]) {
            add(&u, "This key's limit", (limit - left) / limit * 100, nil, spent: left <= 0)
        }
        return u
    }

    private static func deepSeek(_ o: [String: Any]) -> AccountUsage {
        var u = AccountUsage()
        for b in o["balance_infos"] as? [[String: Any]] ?? [] {
            guard let left = number(b["total_balance"]) else { continue }
            u.lines.append("\(money(left, b["currency"] as? String ?? "USD")) left")
        }
        u.out = o["is_available"] as? Bool == false
        return u
    }

    private static func miniMax(_ o: [String: Any]) -> AccountUsage? {
        guard (number((o["base_resp"] as? [String: Any])?["status_code"]) ?? 0) == 0,
              let m = (o["model_remains"] as? [[String: Any]])?.first else { return nil }
        var u = AccountUsage()
        for (label, window, name, end) in [("5-hour limit", "5h", "current_interval", "end_time"), ("Weekly limit", "7d", "current_weekly", "weekly_end_time")] {
            // 1 is active, 2 used up, 3 no limit.
            guard let status = number(m["\(name)_status"]), status != 3, let used = number(m["\(name)_used_percent"]) else { continue }
            add(&u, label, used, number(m[end]).map { Date(timeIntervalSince1970: $0 / 1000) }, spent: status == 2, window: window)
        }
        return u
    }

    private static func openCodeGo(_ o: [String: Any]) -> AccountUsage {
        var u = AccountUsage()
        for (label, window, name) in [("5-hour limit", "5h", "rolling"), ("Weekly limit", "7d", "weekly"), ("Monthly limit", "30d", "monthly")] {
            guard let m = o[name] as? [String: Any], let used = number(m["percent"]) else { continue }
            add(&u, label, used, date(m["resetsAt"]), spent: m["status"] as? String == "rate-limited", window: window)
        }
        return u
    }

    private static func ollama(_ o: [String: Any]) -> AccountUsage {
        var u = AccountUsage()
        let included = o["included"] as? [String: Any] ?? [:]
        let bought = number((o["purchased"] as? [String: Any])?["balance_usd"]) ?? 0
        if let left = number(included["balance_usd"]), let all = number(included["allowance_usd"]), all > 0 {
            add(&u, "Included credits", (all - left) / all * 100, date((included["period"] as? [String: Any])?["until"]), spent: left <= 0)
        }
        // Plans from before credits.
        for (label, window, name) in [("Session limit", "5h", "session"), ("Weekly limit", "7d", "weekly")] {
            guard let m = included[name] as? [String: Any], let left = number(m["remaining_percent"]) else { continue }
            add(&u, label, 100 - left, date(m["resets_at"]), spent: left <= 0, window: window)
        }
        if bought > 0 {
            u.lines.append("\(money(bought)) of bought credits left")
            // They carry on where the plan stops.
            u.out = false
            u.resets = nil
        }
        return u
    }

    private static func kilo(_ b: [String: Any]) -> AccountUsage {
        guard let left = number(b["credits"]) else { return AccountUsage() }
        return AccountUsage(lines: ["\(money(left)) left"], out: b["isDepleted"] as? Bool == true)
    }

    private static func nanoGPT(_ o: [String: Any]) -> AccountUsage {
        guard let left = number(o["usd_spendable_balance"]) ?? number(o["usd_balance"]) else { return AccountUsage() }
        return AccountUsage(lines: ["\(money(left)) left"], out: left <= 0)
    }
}
