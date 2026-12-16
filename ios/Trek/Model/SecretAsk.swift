import Foundation

// A secret an agent asks for (`request_secret`): the request on its thread's row, the value on
// its way to the computer that asked, and that computer's words about it as this app says them.

/// A thread waits for a secret (`ThreadSummary.secret`): the request a `secret` answer goes to.
nonisolated struct SecretAsk: Codable, Hashable {
    /// Empty from a Trek before `secret_answer` (0.4.68): it says what it needs and can't be
    /// given it from here.
    var requestId: String
    /// What the agent calls it: a plain variable name (`GITHUB_TOKEN`).
    var name: String
    /// Why it wants it, in its words.
    var why: String = ""

    /// The first Trek that takes one from a paired device (`FROM_HERE_SINCE` on the Mac).
    static let since = "0.4.68"
}

// Written out, as `RowAsk` is: a field left out mustn't lose the row it came in.
nonisolated extension SecretAsk {
    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        requestId = try c.decodeIfPresent(String.self, forKey: .requestId) ?? ""
        name = try c.decodeIfPresent(String.self, forKey: .name) ?? ""
        why = try c.decodeIfPresent(String.self, forKey: .why) ?? ""
    }
}

/// A secret's value on its way out. Printed, interpolated or dumped it's `…` (a log line, a crash
/// report, a test's failure); only the message that carries it reads it.
nonisolated struct SecretValue: CustomStringConvertible, CustomDebugStringConvertible, CustomReflectable {
    private let value: String

    init(_ value: String) { self.value = value }

    /// The value itself, for the one message that takes it to the computer.
    func reveal() -> String { value }

    var description: String { "…" }
    var debugDescription: String { "SecretValue(…)" }
    var customMirror: Mirror { Mirror(self, children: [:]) }
}

/// What a computer says about a secret's request, for devices that couldn't answer it: "Needs
/// GITHUB_TOKEN. Enter it on this Mac." Here "this Mac" is somewhere else, and the card takes it.
nonisolated enum SecretWords {
    /// "Needs GITHUB_TOKEN. Enter it on this Mac." ("this PC" from Windows): its name.
    static func asked(_ text: String) -> String? {
        between(text, "Needs ", ". Enter it on ")
    }

    /// "Asked for GITHUB_TOKEN on this Mac.": a request that's over, given or not.
    static func closed(_ text: String) -> String? {
        between(text, "Asked for ", " on this ")
    }

    /// "GITHUB_TOKEN saved for this session. The agent has its file's path, not the value."
    static func saved(_ text: String) -> String? {
        between(text, "", " saved for this session. ")
    }

    private static func between(_ text: String, _ start: String, _ end: String) -> String? {
        guard text.hasPrefix(start), let r = text.range(of: end) else { return nil }
        let name = text[text.index(text.startIndex, offsetBy: start.count)..<r.lowerBound]
        // A plain variable name, as the Mac takes no other: anything else is some other notice.
        guard !name.isEmpty, name.allSatisfy({ $0.isASCII && ($0.isLetter || $0.isNumber || $0 == "_") }) else { return nil }
        return String(name)
    }

    /// The notice in `batch` that a closed request was given, for a request never seen here: it was
    /// asked and answered while this device was away, and such a batch has the notices before the
    /// requests they answer. The Mac numbers the two together, the request last, so it's the newest
    /// one numbered below; one notice answers one request (`taken`).
    static func notice(for request: TItem, in batch: [TItem], taken: inout Set<String>) -> String? {
        guard case .notice(let text) = request.body, let name = closed(text) else { return nil }
        let given = batch.filter { item in
            guard case .notice(let t) = item.body else { return false }
            return saved(t) == name && item.seq < request.seq && !taken.contains(item.id)
        }.max { $0.seq < $1.seq }
        if let given { taken.insert(given.id) }
        return given?.id
    }

    static func needs(_ name: String) -> String { "Needs \(name)" }
    static func given(_ name: String) -> String { "\(name) given" }
    static func notGiven(_ name: String) -> String { "\(name) not given" }

    /// Kept in the composer while the card is up, as the Mac keeps it: short, as it's said in a
    /// notice of two lines.
    static let inCard = "The secret goes in the card, not the chat. What you typed stays here."

    /// How the Mac refuses a message that reached it while it waits (its card came up meanwhile).
    static let heldThere = "This thread is waiting for a secret"

    /// The same, where the card can't take it: there's nothing to choose there.
    static func noMessage(_ name: String, agent: String) -> String {
        "\(agent) is waiting for \(name), so no message can go yet. Stop the turn to say something else."
    }

    /// `row` as this app shows it everywhere (the list, the Live Activity, Siri): what it needs,
    /// never "on this Mac". A Trek too old to send the request itself still says its name.
    static func tidied(_ row: ThreadSummary) -> ThreadSummary {
        guard let needs = row.needs, needs.kind == .question, let name = asked(needs.text) else { return row }
        var row = row
        row.needs?.text = Self.needs(name)
        if row.secret == nil { row.secret = SecretAsk(requestId: "", name: name) }
        return row
    }

    /// The transcript as it's drawn: the notice of the request that's waiting gives its place to
    /// the card, and one that's over is a single line, "GITHUB_TOKEN given" or "not given".
    static func shown(_ blocks: [Block], waiting: SecretAsk?) -> [Block] {
        func text(_ b: Block) -> String? { if case .notice(let t) = b.kind { t } else { nil } }
        guard blocks.contains(where: { text($0).map { asked($0) != nil || closed($0) != nil || saved($0) != nil } ?? false }) else { return blocks }
        var out: [Block] = []
        out.reserveCapacity(blocks.count)
        /// Names given by a notice further down, not yet matched to their request.
        var givenBelow: [String: Int] = [:]
        for block in blocks.reversed() {
            guard let t = text(block) else { out.append(block); continue }
            if let name = saved(t) {
                givenBelow[name, default: 0] += 1
                out.append(block.saying(given(name)))
            } else if let name = closed(t) ?? asked(t) {
                if let n = givenBelow[name], n > 0 {
                    givenBelow[name] = n - 1
                } else if closed(t) != nil {
                    out.append(block.saying(notGiven(name)))
                } else if waiting?.name != name {
                    out.append(block.saying(needs(name)))
                }
            } else {
                out.append(block)
            }
        }
        return out.reversed()
    }
}

private extension Block {
    /// The same notice in other words.
    nonisolated func saying(_ text: String) -> Block {
        Block(id: id, itemID: itemID, kind: .notice(text), version: version, count: count, extras: extras)
    }
}
