import Foundation
import Observation

/// What a page may reach on the network: the Mac's rules (`artifact::net` in trek-core;
/// `fixtures/page-net.json` holds both to the same answers). A page is code an agent wrote, so it
/// loads only from the few sources nobody can watch (`LivePage.csp`) until the user allows a site:
/// its card asks, the default being no. Only public https sites can be asked about, never one
/// that leads to this device or its network.
nonisolated enum LivePageNet {
    /// The most sites an "Always allow" list holds, and a page's own.
    static let maxHosts = 64
    /// The most sites a card asks about at once; the rest wait their turn.
    static let shown = 3

    /// Top-level names that are no public site: this device, the local network, reserved names.
    private static let privateNames: Set<String> = [
        "local", "localhost", "localdomain", "internal", "intranet", "lan", "home", "corp", "private", "arpa", "test",
        "invalid", "example", "onion",
    ]

    /// Sites whose owners can read back which files a page asked for (`net::LEAK_HOSTS`).
    private static let leaks: Set<String> = ["cdn.jsdelivr.net", "unpkg.com", "esm.sh", "tile.openstreetmap.org"]

    /// `host` as a public site the user can be asked about, lower case: a DNS name of two labels or
    /// more ending in a real top-level name. Not an IP address, nor a name on the local network.
    static func askable(_ host: String) -> String? {
        let host = asciiLower(host.trimmingCharacters(in: .whitespacesAndNewlines))
        guard !host.isEmpty, host.utf8.count <= 253 else { return nil }
        let labels = host.split(separator: ".", omittingEmptySubsequences: false)
        guard labels.count >= 2, labels.allSatisfy({ label in
            !label.isEmpty && label.utf8.count <= 63 && !label.hasPrefix("-") && !label.hasSuffix("-")
                && label.utf8.allSatisfy { isLetter($0) || (0x30 ... 0x39).contains($0) || $0 == 0x2D }
        }), let top = labels.last else { return nil }
        let isPublic = top.utf8.count >= 2 && top.utf8.allSatisfy(isLetter) && !privateNames.contains(String(top))
        return isPublic || top.hasPrefix("xn--") ? host : nil
    }

    private static func isLetter(_ b: UInt8) -> Bool { (0x61 ... 0x7A).contains(b) }

    /// Lower case for ASCII alone: nothing else may become a letter of a host's name.
    private static func asciiLower(_ s: String) -> String {
        String(decoding: s.utf8.map { (0x41 ... 0x5A).contains($0) ? $0 + 0x20 : $0 }, as: UTF8.self)
    }

    /// The site of `url` if it's an https (or wss) address the card can ask about: no user name in
    /// it, and no port but 443.
    static func host(of url: String) -> String? {
        let url = url.trimmingCharacters(in: .whitespacesAndNewlines)
        let lower = asciiLower(url)
        guard let scheme = ["https://", "wss://"].first(where: lower.hasPrefix) else { return nil }
        let authority = lower.dropFirst(scheme.count).unicodeScalars.prefix { !["/", "?", "#"].contains($0) }
        let name = String(String.UnicodeScalarView(authority))
        guard !name.isEmpty, !name.contains("@"), !name.contains("\\") else { return nil }
        guard let colon = name.lastIndex(of: ":") else { return askable(name) }
        guard ["443", ""].contains(name[name.index(after: colon)...]) else { return nil }
        return askable(String(name[..<colon]))
    }

    /// A list of sites as it's kept: each a public one, once, `maxHosts` at most.
    static func clean(_ hosts: [String]) -> [String] {
        var out: [String] = []
        for host in hosts.compactMap(askable) where !out.contains(host) && out.count < maxHosts { out.append(host) }
        return out
    }

    /// Whether whoever runs `host` can read back what was asked of it.
    static func leaks(_ host: String) -> Bool { leaks.contains(asciiLower(host)) }

    /// "a.example.com, b.example.com and c.example.com".
    static func list(_ hosts: [String]) -> String {
        guard let last = hosts.last, hosts.count > 1 else { return hosts.first ?? "" }
        return hosts.dropLast().joined(separator: ", ") + " and " + last
    }

    /// The card's question about `hosts`, in the Mac's words.
    static func question(_ hosts: [String]) -> String {
        "This page wants to load from \(list(hosts))."
            // The path a page asks for can spell out what it knows.
            + (hosts.contains(where: leaks) ? " Anyone can see which files a page asks this host for." : "")
    }

    /// The policy for a page the user allowed `hosts`: `LivePage.csp` with each site beside the
    /// open sources.
    static func csp(_ hosts: [String]) -> String {
        let hosts = clean(hosts)
        guard !hosts.isEmpty else { return LivePage.csp }
        // Each directive's sources end in this one.
        let last = "https://unpkg.com/@maplibre/maplibre-gl-leaflet@0.1.4/"
        return LivePage.csp.replacingOccurrences(of: last, with: last + hosts.map { " https://\($0)" }.joined())
    }

    /// Whether an address, its bytes in network order, is on this device or its local network.
    static func isLocal(_ ip: [UInt8]) -> Bool {
        if ip.count == 4 {
            let (a, b) = (ip[0], ip[1])
            return a == 127 || a == 10 || (a == 172 && (16 ... 31).contains(b)) || (a == 192 && b == 168)
                || (a == 169 && b == 254) || ip == [0, 0, 0, 0] || ip == [255, 255, 255, 255]
                || (a == 100 && (64 ..< 128).contains(b))
        }
        guard ip.count == 16 else { return true }
        // An IPv4 address mapped into IPv6 is itself.
        if ip.prefix(10).allSatisfy({ $0 == 0 }), ip[10] == 0xFF, ip[11] == 0xFF { return isLocal(Array(ip[12...])) }
        let unspecifiedOrLoopback = ip.prefix(15).allSatisfy { $0 == 0 } && ip[15] <= 1
        return unspecifiedOrLoopback || ip[0] & 0xFE == 0xFC || (ip[0] == 0xFE && ip[1] & 0xC0 == 0x80)
    }

    /// Of `hosts`, the ones whose name leads to this device or its network as it resolves now: a
    /// public-looking name mustn't hand a page a way to what isn't public.
    static func local(_ hosts: [String], resolve: (String) -> [[UInt8]]) -> [String] {
        hosts.filter { resolve($0).contains(where: isLocal) }
    }

    /// `host`'s addresses from the system's resolver. Blocks: never on the main thread.
    static func addresses(_ host: String) -> [[UInt8]] {
        var hints = addrinfo()
        hints.ai_socktype = SOCK_STREAM
        var found: UnsafeMutablePointer<addrinfo>?
        guard getaddrinfo(host, "443", &hints, &found) == 0 else { return [] }
        defer { freeaddrinfo(found) }
        var out: [[UInt8]] = []
        var next = found
        while let info = next?.pointee {
            if info.ai_family == AF_INET {
                info.ai_addr.withMemoryRebound(to: sockaddr_in.self, capacity: 1) { p in
                    out.append(withUnsafeBytes(of: p.pointee.sin_addr) { Array($0) })
                }
            } else if info.ai_family == AF_INET6 {
                info.ai_addr.withMemoryRebound(to: sockaddr_in6.self, capacity: 1) { p in
                    out.append(withUnsafeBytes(of: p.pointee.sin6_addr) { Array($0) })
                }
            }
            next = info.ai_next
        }
        return out
    }
}

/// What a card asks about: the sites its page tried to load from and the policy stopped, until
/// each is allowed or refused (the Mac's `net::Asks`).
nonisolated struct LivePageAsks: Equatable {
    /// Waiting for an answer, in the order they were stopped.
    private var pending: [String] = []
    /// Refused for this page: not asked about again.
    private var refused: [String] = []

    /// The policy stopped the page loading `url`: true when that's a new site to ask about.
    mutating func stopped(_ url: String, allowed: [String]) -> Bool {
        guard let host = LivePageNet.host(of: url), !allowed.contains(host), !refused.contains(host), !pending.contains(host),
              pending.count + refused.count < LivePageNet.maxHosts else { return false }
        pending.append(host)
        return true
    }

    /// The sites the card names now: an answer is for exactly these.
    var shown: [String] { Array(pending.prefix(LivePageNet.shown)) }

    /// The user answered for exactly `hosts`, the ones drawn: each counts only if it still waits.
    /// The ones to allow.
    mutating func answer(_ allow: Bool, _ hosts: [String]) -> [String] {
        let answered = pending.filter(hosts.contains)
        pending.removeAll(where: hosts.contains)
        if allow { return answered }
        refused += answered
        return []
    }

    /// `hosts` are refused whatever was answered: they lead to this device or its network.
    mutating func refuse(_ hosts: [String]) {
        pending.removeAll(where: hosts.contains)
        refused += hosts.filter { !refused.contains($0) }
    }

    /// Sites allowed elsewhere meanwhile need no answer here.
    mutating func settle(_ allowed: [String]) { pending.removeAll(where: allowed.contains) }
}

/// What the user has said pages may load from, and what their cards are asking. Kept by page (its
/// HTML) until the app quits, but for "Always allow", which Settings lists and takes back.
@MainActor @Observable
final class LivePageSites {
    static let shared = LivePageSites(defaults: .standard)

    enum Answer { case once, always, no }

    /// The sites every page may load from, kept on this device.
    private(set) var always: [String]
    private var once: [Int: [String]] = [:]
    private var asks: [Int: LivePageAsks] = [:]
    /// When the sites each card names last changed: a tap this soon after may be for sites the
    /// user hasn't read.
    @ObservationIgnored private var changed: [Int: ContinuousClock.Instant] = [:]
    @ObservationIgnored private let defaults: UserDefaults
    @ObservationIgnored private let resolve: @Sendable (String) -> [[UInt8]]

    static let key = "TrekPageSites"
    static let settle: Duration = .milliseconds(300)

    init(defaults: UserDefaults, resolve: @escaping @Sendable (String) -> [[UInt8]] = { LivePageNet.addresses($0) }) {
        self.defaults = defaults
        self.resolve = resolve
        always = LivePageNet.clean(defaults.stringArray(forKey: Self.key) ?? [])
    }

    /// The sites page `page` may load from besides the open ones.
    func allowed(_ page: Int) -> [String] {
        always + (once[page] ?? []).filter { !always.contains($0) }
    }

    /// The sites page `page`'s card asks about now.
    func asking(_ page: Int) -> [String] {
        let allowed = allowed(page)
        return (asks[page]?.shown ?? []).filter { !allowed.contains($0) }
    }

    /// The policy stopped page `page` loading `url`.
    func stopped(_ page: Int, _ url: String) {
        change(page) { [allowed = allowed(page)] asks in
            asks.settle(allowed)
            _ = asks.stopped(url, allowed: allowed)
        }
    }

    private func change<T>(_ page: Int, _ body: (inout LivePageAsks) -> T) -> T {
        var mine = asks[page] ?? LivePageAsks()
        let before = mine.shown
        let out = body(&mine)
        if mine.shown != before { changed[page] = .now }
        if asks[page] != mine { asks[page] = mine }
        return out
    }

    /// The user answered page `page`'s card about `hosts`, the ones it drew. Allowed sites are
    /// looked up first: those that lead to this device or its network are refused instead, and
    /// returned.
    @discardableResult
    func answer(_ page: Int, _ answer: Answer, _ hosts: [String]) async -> [String] {
        if let at = changed[page], at.duration(to: .now) < Self.settle { return [] }
        let hosts = change(page) { $0.answer(answer != .no, hosts) }
        guard answer != .no, !hosts.isEmpty else { return [] }
        let resolve = resolve
        let local = await Task.detached { LivePageNet.local(hosts, resolve: resolve) }.value
        if !local.isEmpty { change(page) { $0.refuse(local) } }
        let allow = hosts.filter { !local.contains($0) }
        if answer == .always {
            always = LivePageNet.clean(always + allow)
            defaults.set(always, forKey: Self.key)
        } else {
            once[page, default: []] += allow
        }
        return local
    }

    /// Takes back an "Always allow": its pages ask again.
    func forget(_ host: String) {
        always.removeAll { $0 == host }
        defaults.set(always, forKey: Self.key)
    }
}
