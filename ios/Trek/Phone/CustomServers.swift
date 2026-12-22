import Foundation

/// A server the user added that speaks OpenAI's Chat Completions: Ollama, LM Studio or llama.cpp
/// on their own network or Tailscale, or a company's gateway (the desktop's `CustomEndpoint`).
/// Its key, when it has one, is in the Keychain (`PhoneKeys`, under `keyName`), never in here.
nonisolated struct CustomServer: Codable, Equatable, Identifiable, Hashable, Sendable {
    var id: String = UUID().uuidString.lowercased()
    var name: String
    /// As `CustomServers.address` gives it: scheme, host, port and path, no trailing slash.
    var baseURL: String
    /// Model ids typed by hand, for a server that doesn't list its own.
    var typed: [String] = []

    var keyName: String { CustomServers.prefix + id }
    var agentKey: String { "direct:\(keyName)" }

    /// Its host and port, which a yes to send there is for.
    var place: String { URL(string: baseURL).flatMap(CustomServers.place) ?? baseURL }

    var isNearby: Bool { URL(string: baseURL)?.host().map(CustomServers.isLocal) ?? false }

    /// The logo of what usually answers at its port.
    var logo: String? {
        switch URL(string: baseURL)?.port {
        case 11434: "ollama"
        case 1234: "lmstudio"
        default: nil
        }
    }

    var info: PhoneProviderInfo {
        PhoneProviderInfo(id: keyName, name: name, baseURL: baseURL, wire: .openAIChat, keyHint: "optional", keysPage: "",
                          starters: [], streamUsage: false, blurb: place)
    }

    /// What its list says, then what was typed and isn't in it.
    var models: [ModelOption] {
        let listed = PhoneModelLists.cached(keyName)
        return listed + typed.filter { t in !listed.contains { $0.id == t } }.map { ModelOption(id: $0, label: $0) }
    }
}

nonisolated enum CustomServers {
    static let prefix = "custom:"
    private static let key = "customServers"

    static func all() -> [CustomServer] {
        UserDefaults.standard.data(forKey: key).flatMap { try? JSONDecoder().decode([CustomServer].self, from: $0) } ?? []
    }

    static func server(_ id: String) -> CustomServer? { all().first { $0.id == id } }

    static func server(agent: String?) -> CustomServer? {
        guard let agent, agent.hasPrefix("direct:" + prefix) else { return nil }
        return server(String(agent.dropFirst("direct:".count + prefix.count)))
    }

    /// Adds it, or replaces the one with its id.
    static func save(_ s: CustomServer) {
        var list = all()
        if let i = list.firstIndex(where: { $0.id == s.id }) {
            // Another address: what the old one listed isn't there.
            if list[i].baseURL != s.baseURL { PhoneModelLists.forget(s.keyName) }
            list[i] = s
        } else {
            list.append(s)
        }
        store(list)
    }

    /// Gone, with its key and its list. False when the Keychain kept the key: then it stays.
    static func remove(_ s: CustomServer) -> Bool {
        guard PhoneKeys.remove(s.keyName) else { return false }
        PhoneModelLists.forget(s.keyName)
        store(all().filter { $0.id != s.id })
        return true
    }

    private static func store(_ list: [CustomServer]) {
        if let data = try? JSONEncoder().encode(list) { UserDefaults.standard.set(data, forKey: key) }
        DispatchQueue.main.async { NotificationCenter.default.post(name: PhoneKeys.changed, object: prefix) }
    }

    // MARK: Addresses

    struct BadAddress: Error, Equatable { var words: String }

    /// What the user typed as a base URL: `192.168.1.20:11434` becomes
    /// `http://192.168.1.20:11434/v1`, `llm.example.com` becomes `https://llm.example.com/v1`.
    /// Plain http is for local addresses only: anywhere else the words would cross the internet
    /// for anyone to read.
    static func address(_ raw: String) throws(BadAddress) -> String {
        var s = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !s.isEmpty else { throw BadAddress(words: "Type the server's address.") }
        guard !s.contains(where: \.isWhitespace) else { throw BadAddress(words: "An address has no spaces in it.") }
        let bare = !s.contains("://")
        if bare { s = "http://" + s }
        guard var c = URLComponents(string: s), let scheme = c.scheme?.lowercased(), let host = c.host?.lowercased(), !host.isEmpty else {
            throw BadAddress(words: "That isn't an address Trek can read. It looks like http://192.168.1.20:11434 or https://llm.example.com/v1.")
        }
        guard scheme == "http" || scheme == "https" else { throw BadAddress(words: "The address starts with https://, or http:// for a server on your own network.") }
        guard c.user == nil, c.password == nil else { throw BadAddress(words: "Leave the name and password out of the address. A key goes in its own field.") }
        c.scheme = scheme
        c.host = host
        if !isLocal(host) {
            if bare { c.scheme = "https" } else if scheme == "http" {
                throw BadAddress(words: "\(host) isn't on your own network, so it needs https://. Over http:// anyone on the way could read your messages.")
            }
        }
        c.query = nil
        c.fragment = nil
        var path = c.path
        while path.hasSuffix("/") { path.removeLast() }
        // The whole address of a call, copied from a server's docs.
        for end in ["/chat/completions", "/completions", "/models", "/responses"] where path.hasSuffix(end) { path.removeLast(end.count) }
        c.path = path.isEmpty ? "/v1" : path
        guard let out = c.url?.absoluteString else { throw BadAddress(words: "That isn't an address Trek can read.") }
        return out
    }

    /// An address's host and port, an IPv6 one in its brackets.
    static func place(_ u: URL) -> String? {
        guard let h = u.host() else { return nil }
        let host = h.contains(":") ? "[\(h)]" : h
        return u.port.map { "\(host):\($0)" } ?? host
    }

    /// Where an address is: its scheme, host and port. A key given for one goes to no other.
    static func origin(_ base: String) -> String {
        guard let u = URL(string: base) else { return base }
        return "\(u.scheme ?? "")://\(u.host() ?? ""):\(u.port.map(String.init) ?? "")"
    }

    /// What a server is called until the user names it: the app that usually answers at its port,
    /// else its host.
    static func name(for base: String) -> String {
        guard let u = URL(string: base) else { return base }
        switch u.port {
        case 11434: return "Ollama"
        case 1234: return "LM Studio"
        default: return u.host() ?? base
        }
    }

    /// An address of the user's own: this device, the local network, or their tailnet.
    static func isLocal(_ host: String) -> Bool {
        let h = host.lowercased().trimmingCharacters(in: CharacterSet(charactersIn: "[]"))
        if h == "localhost" || h == "::1" { return true }
        if h.contains(":") {
            // IPv6: unique local (fc00::/7, Tailscale's among them) and link-local (fe80::/10).
            guard let first = UInt16(h.prefix { $0 != ":" }, radix: 16) else { return false }
            return first & 0xfe00 == 0xfc00 || first & 0xffc0 == 0xfe80
        }
        let parts = h.split(separator: ".", omittingEmptySubsequences: false)
        // Plain decimals only: a system may read 010.8.8.8 or 0x08080808 as a public address.
        if parts.allSatisfy({ $0.first?.isNumber == true && ($0.hasPrefix("0x") || $0.allSatisfy(\.isNumber)) }),
           parts.count != 4 || parts.contains(where: { UInt8($0).map(String.init) != String($0) }) { return false }
        if parts.count == 4, parts.allSatisfy({ UInt8($0) != nil }) {
            let b = parts.compactMap { UInt8($0) }
            switch (b[0], b[1]) {
            case (10, _), (127, _), (192, 168), (169, 254): return true
            case (172, 16...31): return true
            // Tailscale's addresses (100.64.0.0/10).
            case (100, 64...127): return true
            default: return false
            }
        }
        // Names only a local network or tailnet answers for.
        if parts.count == 1 { return !h.isEmpty }
        return [".local", ".lan", ".home.arpa", ".internal", ".ts.net"].contains { h.hasSuffix($0) }
    }
}

/// Asking a server whether it answers, by reading its list of models: what it has, or what's
/// wrong in words someone can act on.
nonisolated enum CustomServerCheck: Equatable, Sendable {
    case works([ModelOption])
    /// It answers, but lists no models: their ids are typed.
    case noList
    case failed(String)

    static func run(_ baseURL: String, key: String, session: URLSession = .accounts) async -> CustomServerCheck {
        guard let url = URL(string: baseURL + "/models"), let host = url.host() else { return .failed("That isn't an address Trek can read.") }
        let place = CustomServers.place(url) ?? host
        var req = URLRequest(url: url, timeoutInterval: 12)
        let key = key.trimmingCharacters(in: .whitespacesAndNewlines)
        if !key.isEmpty { req.setValue("Bearer \(key)", forHTTPHeaderField: "Authorization") }
        req.setValue("application/json", forHTTPHeaderField: "Accept")
        do {
            let (data, response) = try await session.data(for: req, delegate: StayPut())
            let status = (response as? HTTPURLResponse)?.statusCode ?? 0
            switch status {
            case 200:
                guard (try? JSONSerialization.jsonObject(with: data)) != nil else {
                    return .failed("\(place) answered with a web page, not with models. Check the address: it usually ends in /v1.")
                }
                let models = PhoneCatalog.models(from: data, provider: CustomServers.prefix)
                return models.isEmpty ? .noList : .works(models)
            case 401, 403:
                return .failed(key.isEmpty ? "\(place) wants a key. Add the one it was set up with." : "\(place) refused this key.")
            case 404, 405, 501:
                return .noList
            case 300..<400:
                return .failed("\(place) sends this address somewhere else. Use the address it ends up at.")
            case 500...:
                return .failed("\(place) answered with an error of its own (\(status)). Is it still starting up?")
            default:
                return .failed("\(place) answered \(status). Check the address: it usually ends in /v1.")
            }
        } catch let e as URLError {
            return .failed(words(e, place: place, host: host))
        } catch {
            return .failed("\(place) couldn't be reached: \(error.localizedDescription)")
        }
    }

    static func words(_ e: URLError, place: String, host: String) -> String {
        let local = CustomServers.isLocal(host)
        switch e.code {
        case .cannotFindHost, .dnsLookupFailed:
            return local
                ? "No device called \(host) was found. Are both on the same Wi-Fi, or both on Tailscale? Its number (like 192.168.1.20) works too."
                : "There's no server called \(host). Check the spelling."
        case .cannotConnectToHost:
            return local
                ? "\(host) is there, but nothing answers at \(place). Is the server running, and set to answer other devices and not just its own computer?"
                : "\(place) didn't take the connection. Check the address and its port."
        case .timedOut:
            return local
                ? "\(place) didn't answer. Is that device awake, on the same network, and its firewall letting this \(ThisDevice.noun) in?"
                : "\(place) didn't answer in time. Try again, or check the address."
        case .notConnectedToInternet, .networkConnectionLost, .dataNotAllowed:
            // iOS says this too when local network access was turned down.
            return local
                ? "This \(ThisDevice.noun) couldn't get to \(place). Check Wi-Fi, and that Trek may use your local network: Settings › Apps › Trek › Local Network."
                : "This \(ThisDevice.noun) is offline."
        case .secureConnectionFailed, .serverCertificateUntrusted, .serverCertificateHasBadDate, .serverCertificateHasUnknownRoot, .serverCertificateNotYetValid, .clientCertificateRejected:
            return local
                ? "\(place) doesn't offer a secure connection this \(ThisDevice.noun) trusts. On your own network, http:// works too."
                : "\(place)'s certificate isn't one this \(ThisDevice.noun) trusts, so Trek didn't send anything."
        case .appTransportSecurityRequiresSecureConnection:
            return "iOS doesn't allow http:// to \(host). Use https://, or the server's number on your network."
        default:
            return "\(place) couldn't be reached: \(e.localizedDescription)"
        }
    }
}
