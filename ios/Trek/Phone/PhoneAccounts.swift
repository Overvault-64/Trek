import Foundation

// Several accounts of one service on this phone (docs/PHONE_STANDALONE.md, "Accounts"): two
// OpenRouter accounts, a work and a personal ChatGPT. Each is an agent of its own to threads
// (`direct:openrouter#…`), so a thread stays on the account it was started on until the user
// moves it.

/// How an account is told from another of the same service: after a `#`, in the agent's key and in
/// the name its key, token and model list are kept under. One saved before there could be several
/// has none and stays as it is; no other is ever given its name.
nonisolated enum AccountKey {
    static let mark: Character = "#"

    /// The service without the account: `openrouter#k3x` and `openrouter` are both `openrouter`.
    static func base(_ key: String) -> String {
        key.firstIndex(of: mark).map { String(key[..<$0]) } ?? key
    }

    /// Which account, where the key says.
    static func slot(_ key: String) -> String? {
        key.firstIndex(of: mark).map { String(key[key.index(after: $0)...]) }
    }

    /// The name for one more account of `provider`: a slot nobody had (made from the time, so names
    /// sort oldest first). Not the plain name when it's free: an account removed from here, or
    /// another device's synced key, had that one, and its threads aren't this account's.
    static func next(for provider: String, taken: Set<String>, now: Date = Date()) -> String {
        let time = String(Int(now.timeIntervalSince1970 * 1000), radix: 36)
        while true {
            let name = "\(provider)\(mark)\(time)\(String(Int.random(in: 36 ..< 1296), radix: 36))"
            if !taken.contains(name) { return name }
        }
    }
}

/// One account of a service this phone calls with a key or a sign-in of the user's.
nonisolated struct PhoneAccount: Identifiable, Hashable, Sendable {
    /// Its name in the Keychain (`AccountKey`).
    var name: String
    var provider: String
    /// The user's own name for it.
    var label: String?
    /// Who it is, as the service said at the sign-in.
    var who: String?
    /// Signed in with the browser, not with a key pasted here.
    var signedIn = false
    /// The sign-in has ended: it can't run anything until the user signs in again.
    var ended = false

    var id: String { name }
    var agentKey: String { "direct:\(name)" }

    /// As lists show it. One nobody named is called by its service, and its number where there
    /// are several: "MiniMax", "MiniMax 2".
    func title(among all: [PhoneAccount]) -> String {
        if let label { return label }
        if let who { return who }
        let service = PhoneCatalog.provider(provider)?.name ?? provider
        guard all.count > 1, let i = all.sorted(by: { $0.name < $1.name }).firstIndex(where: { $0.name == name }) else { return service }
        return "\(service) \(i + 1)"
    }

    // MARK: Which there are

    /// Every account on this phone, by service in the catalog's order; the one new threads use
    /// first, then oldest first.
    static func all(keys: Set<String> = PhoneKeys.names()) -> [PhoneAccount] {
        let signIns = SignIns.names()
        let names = keys.union(signIns)
        return PhoneCatalog.providers.flatMap { p in
            let first = AccountDefaults.name(p.id)
            return names.filter { AccountKey.base($0) == p.id }.sorted { a, b in
                if (a == first) != (b == first) { return a == first }
                return a < b
            }.map { name in
                let record = signIns.contains(name) ? SignIns.record(name) : nil
                return PhoneAccount(name: name, provider: p.id, label: AccountLabels.label(name), who: record?.name,
                                    signedIn: record != nil, ended: !keys.contains(name) || record?.ended == true)
            }
        }
    }

    static func of(_ provider: String) -> [PhoneAccount] { all().filter { $0.provider == provider } }
}

/// The names the user gives accounts. Not secrets: UserDefaults.
nonisolated enum AccountLabels {
    /// As long as the computer allows (`accounts.rs`, `LABEL_MAX`).
    static let longest = 32
    private static let key = "phone.account.labels"

    static func label(_ account: String) -> String? {
        (UserDefaults.standard.dictionary(forKey: key) as? [String: String])?[account]
    }

    /// For a chip: an email without its domain, and nothing longer than a word or two.
    static func short(_ label: String) -> String {
        let name = label.contains("@") ? String(label.prefix { $0 != "@" }) : label
        return name.count > 14 ? String(name.prefix(13)) + "…" : name
    }

    /// Nil or nothing but spaces: the account's own name again.
    static func set(_ label: String?, for account: String) {
        var all = UserDefaults.standard.dictionary(forKey: key) as? [String: String] ?? [:]
        let label = String((label ?? "").trimmingCharacters(in: .whitespacesAndNewlines).prefix(longest))
        all[account] = label.isEmpty ? nil : label
        UserDefaults.standard.set(all, forKey: key)
    }
}

/// Which account of a service new threads use, where there are several.
nonisolated enum AccountDefaults {
    private static func key(_ provider: String) -> String { "phone.account.default.\(provider)" }
    static func name(_ provider: String) -> String? { UserDefaults.standard.string(forKey: key(provider)) }
    static func set(_ name: String?, for provider: String) { UserDefaults.standard.set(name, forKey: key(provider)) }
}

// MARK: At a limit

/// A turn stopped by the account's usage limit, or by its credit running out.
nonisolated struct PhoneLimitReached: LocalizedError, Equatable, Sendable {
    var words: String
    /// When it resets, where the service says.
    var resets: Date?
    var errorDescription: String? { words }
}

/// The accounts that ran out, by agent key, until they reset; or for an hour where the service
/// doesn't say when (as the computer counts it), so another try isn't kept from the user for long.
nonisolated enum PhoneLimits {
    static let changed = Notification.Name("PhoneLimitsChanged")
    private static let key = "phone.account.limits"
    static let unknown: TimeInterval = 3600

    private static func all() -> [String: Double] { UserDefaults.standard.dictionary(forKey: key) as? [String: Double] ?? [:] }

    /// The agents at their limit now.
    static func out(now: Date = Date()) -> Set<String> {
        Set(all().filter { $0.value > now.timeIntervalSince1970 }.keys)
    }

    static func isOut(_ agent: String, now: Date = Date()) -> Bool { out(now: now).contains(agent) }

    static func mark(_ agent: String, until: Date?, now: Date = Date()) {
        var kept = all().filter { $0.value > now.timeIntervalSince1970 }
        kept[agent] = max(until ?? .distantPast, now.addingTimeInterval(until == nil ? unknown : 1)).timeIntervalSince1970
        store(kept)
    }

    static func clear(_ agent: String) {
        var kept = all()
        guard kept.removeValue(forKey: agent) != nil else { return }
        store(kept)
    }

    private static func store(_ all: [String: Double]) {
        UserDefaults.standard.set(all, forKey: key)
        DispatchQueue.main.async { NotificationCenter.default.post(name: changed, object: nil) }
    }
}

// MARK: What was used from here

/// What each account answered on this phone in the last seven days, counted here: for the
/// services that give no figure of their own, and beside those that do.
nonisolated enum PhoneTally {
    struct Week: Equatable, Sendable {
        var answers = 0
        var tokens = 0

        /// "12 answers · 48K tokens on this iPhone in the last 7 days".
        var words: String? {
            guard answers > 0 else { return nil }
            let count = "\(answers) answer\(answers == 1 ? "" : "s")"
            let used = tokens > 0 ? " · \(tokens.formatted(.number.notation(.compactName))) tokens" : ""
            return "\(count)\(used) on this \(ThisDevice.noun) in the last 7 days"
        }
    }

    private static let key = "phone.account.tally"
    private static func day(_ d: Date) -> Int { Int(d.timeIntervalSince1970 / 86_400) }

    /// `[agent: [day: [answers, tokens]]]`.
    private static func all() -> [String: [String: [Int]]] {
        UserDefaults.standard.dictionary(forKey: key) as? [String: [String: [Int]]] ?? [:]
    }

    static func add(_ agent: String, tokens: Int, now: Date = Date()) {
        var kept = all()
        let today = day(now)
        var days = (kept[agent] ?? [:]).filter { (Int($0.key) ?? 0) > today - 7 }
        let was = days["\(today)"] ?? [0, 0]
        days["\(today)"] = [was[0] + 1, (was.count > 1 ? was[1] : 0) + max(tokens, 0)]
        kept[agent] = days
        UserDefaults.standard.set(kept, forKey: key)
    }

    static func week(_ agent: String, now: Date = Date()) -> Week {
        let today = day(now)
        return (all()[agent] ?? [:]).reduce(into: Week()) { sum, day in
            guard let d = Int(day.key), d > today - 7, day.value.count == 2 else { return }
            sum.answers += day.value[0]
            sum.tokens += day.value[1]
        }
    }

    static func forget(_ agent: String) {
        var kept = all()
        kept[agent] = nil
        UserDefaults.standard.set(kept, forKey: key)
    }
}
