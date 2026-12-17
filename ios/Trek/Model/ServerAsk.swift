import Foundation

// What a remote server asks the person before it does something an agent called it for (Google's
// do, before they bin, send or share): the question on its thread's row, its choices and fields as
// they came, and the answer under the server's own names (docs/MOBILE.md, "What a server asks").

/// A thread waits for the person's answer to a server (`ThreadSummary.server`, 0.4.82).
nonisolated struct ServerAsk: Codable, Hashable {
    var requestId: String = ""
    var form: ServerForm = ServerForm()
    /// Whether a choice the server keeps may be picked from here (the Mac's Settings › Phone).
    var lasting: Bool = false

    /// A card that has only just come up takes no tap yet: it may have come up under one meant for
    /// what was there before, such as the first of two questions. (The Mac's `CLICK_GUARD`.)
    static let tapGuard: Duration = .milliseconds(400)

    /// Whether a card up since `up` takes a tap.
    static func takesTaps(up: ContinuousClock.Instant?, now: ContinuousClock.Instant = .now) -> Bool {
        up.map { $0.duration(to: now) >= tapGuard } ?? false
    }
}

/// `trek_core::server_form::ServerForm`.
nonisolated struct ServerForm: Codable, Hashable {
    /// The connection that asks, and the account it's signed in to.
    var from: String = ""
    var account: String? = nil
    /// The tool by its own name, and in words: what's shown is the words.
    var tool: String = ""
    var label: String = ""
    /// The server's words, plain: nothing in them acts.
    var message: String = ""
    var fields: [ServerField] = []
    /// It has asked about this call before: its question had run out, or it has one more.
    var again: Bool = false

    /// "Gmail asks before “trash thread”".
    var title: String { "\(from) asks before “\(label)”" }

    /// The choices, when the whole question is one pick: a row of buttons, answered with one tap.
    var buttons: (field: ServerField, choices: [ServerChoice])? {
        guard fields.count == 1, fields[0].kind == .choice, fields[0].choices.count <= 8 else { return nil }
        return (fields[0], fields[0].choices)
    }

    /// Whether any choice, or any yes, is kept at the server.
    var lasts: Bool { fields.contains { $0.lasting || $0.choices.contains(where: \.lasting) } }

    /// Whether `given` picks anything the server would keep for later.
    func picksLasting(_ given: [String: ServerValue]) -> Bool {
        fields.contains { f in
            guard let v = given[f.key] else { return false }
            return (f.lasting && v == .yes(true)) || f.choices.contains { $0.lasting && v.has($0.value) }
        }
    }

    /// What's filled in to begin with: the server's suggestions, but never a choice it would keep.
    var suggested: [String: ServerValue] {
        guard buttons == nil else { return [:] }
        return fields.reduce(into: [:]) { out, f in
            guard let d = f.default, !f.lasting, !picksLasting([f.key: d]) else { return }
            out[f.key] = d
        }
    }

    /// Nothing that's needed is missing. (What a field takes, the computer checks.)
    func complete(_ given: [String: ServerValue]) -> Bool {
        fields.allSatisfy { !$0.required || !(given[$0.key]?.isEmpty ?? true) }
    }

    /// `given` as it goes: only what was asked for, nothing empty, a number as a number.
    func answer(_ given: [String: ServerValue]) -> [String: ServerValue] {
        fields.reduce(into: [:]) { out, f in
            guard let v = given[f.key], !v.isEmpty else { return }
            if f.kind == .number, case .text(let t) = v {
                let t = t.trimmingCharacters(in: .whitespaces)
                out[f.key] = Int(t).map { .whole($0) } ?? Double(t).map { .number($0) } ?? .text(t)
            } else {
                out[f.key] = v
            }
        }
    }
}

nonisolated struct ServerField: Codable, Hashable {
    enum Kind: String, Codable { case text, number, yesNo = "yes_no", choice, several, unknown }
    var key: String
    var title: String
    var about: String = ""
    var required: Bool = false
    var kind: Kind
    var choices: [ServerChoice] = []
    var whole: Bool = false
    var format: String? = nil
    var `default`: ServerValue? = nil
    /// A yes or no whose yes is kept for later, by the server.
    var lasting: Bool = false
}

nonisolated struct ServerChoice: Codable, Hashable {
    var value: String
    var title: String
    /// It's kept for later, by the server.
    var lasting: Bool = false
    /// It says no.
    var no: Bool = false
}

/// What a field holds.
nonisolated enum ServerValue: Codable, Hashable {
    case text(String), whole(Int), number(Double), yes(Bool), several([String])

    var isEmpty: Bool {
        switch self {
        case .text(let t): t.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        case .several(let all): all.isEmpty
        default: false
        }
    }

    /// Whether choice `value` is picked in it.
    func has(_ value: String) -> Bool {
        switch self {
        case .text(let t): t == value
        case .several(let all): all.contains(value)
        default: false
        }
    }

    /// As it's typed.
    var typed: String {
        switch self {
        case .text(let t): t
        case .whole(let n): String(n)
        case .number(let n): String(n)
        default: ""
        }
    }

    var json: Any {
        switch self {
        case .text(let t): t
        case .whole(let n): n
        case .number(let n): n
        case .yes(let b): b
        case .several(let all): all
        }
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.singleValueContainer()
        if let b = try? c.decode(Bool.self) { self = .yes(b) }
        else if let n = try? c.decode(Int.self) { self = .whole(n) }
        else if let n = try? c.decode(Double.self) { self = .number(n) }
        else if let t = try? c.decode(String.self) { self = .text(t) }
        else { self = .several(try c.decode([String].self)) }
    }

    func encode(to encoder: Encoder) throws {
        var c = encoder.singleValueContainer()
        switch self {
        case .text(let t): try c.encode(t)
        case .whole(let n): try c.encode(n)
        case .number(let n): try c.encode(n)
        case .yes(let b): try c.encode(b)
        case .several(let all): try c.encode(all)
        }
    }
}

// Written out, as `SecretAsk` is: a field left out mustn't lose the row it came in. A field this
// app doesn't know makes the form one it can't show (`readable`).
nonisolated extension ServerAsk {
    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        requestId = try c.decodeIfPresent(String.self, forKey: .requestId) ?? ""
        form = try c.decodeIfPresent(ServerForm.self, forKey: .form) ?? ServerForm()
        lasting = try c.decodeIfPresent(Bool.self, forKey: .lasting) ?? false
    }

    /// All of it can be shown here: half a question isn't put to anybody.
    var readable: Bool { !requestId.isEmpty && !form.from.isEmpty && !form.fields.contains { $0.kind == .unknown } }
}

nonisolated extension ServerForm {
    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        from = try c.decodeIfPresent(String.self, forKey: .from) ?? ""
        account = try c.decodeIfPresent(String.self, forKey: .account)
        tool = try c.decodeIfPresent(String.self, forKey: .tool) ?? ""
        label = try c.decodeIfPresent(String.self, forKey: .label) ?? tool
        message = try c.decodeIfPresent(String.self, forKey: .message) ?? ""
        fields = try c.decodeIfPresent([ServerField].self, forKey: .fields) ?? []
        again = try c.decodeIfPresent(Bool.self, forKey: .again) ?? false
    }
}

nonisolated extension ServerField {
    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        key = try c.decodeIfPresent(String.self, forKey: .key) ?? ""
        title = try c.decodeIfPresent(String.self, forKey: .title) ?? key
        about = try c.decodeIfPresent(String.self, forKey: .about) ?? ""
        required = try c.decodeIfPresent(Bool.self, forKey: .required) ?? false
        kind = (try c.decodeIfPresent(String.self, forKey: .kind)).flatMap(Kind.init) ?? .unknown
        choices = try c.decodeIfPresent([ServerChoice].self, forKey: .choices) ?? []
        whole = try c.decodeIfPresent(Bool.self, forKey: .whole) ?? false
        format = try c.decodeIfPresent(String.self, forKey: .format)
        `default` = try? c.decodeIfPresent(ServerValue.self, forKey: .default)
        lasting = try c.decodeIfPresent(Bool.self, forKey: .lasting) ?? false
    }
}

nonisolated extension ServerChoice {
    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        value = try c.decode(String.self, forKey: .value)
        title = try c.decodeIfPresent(String.self, forKey: .title) ?? value
        lasting = try c.decodeIfPresent(Bool.self, forKey: .lasting) ?? false
        no = try c.decodeIfPresent(Bool.self, forKey: .no) ?? false
    }
}

/// What a computer says of it to devices that can't show it: "Gmail asks before “trash thread”.
/// Answer it on this Mac." Here the card takes it.
nonisolated enum ServerAskWords {
    /// `row` as this app shows it everywhere: what's asked, without where else to answer it.
    static func tidied(_ row: ThreadSummary) -> ThreadSummary {
        guard let ask = row.server else { return row }
        var row = row
        guard ask.readable else { row.server = nil; return row }
        if row.needs?.kind == .question { row.needs?.text = ask.form.title }
        return row
    }

    /// The transcript as it's drawn: the waiting question's notice gives its place to the card, and
    /// one that's over leaves the line that says what was picked.
    static func shown(_ blocks: [Block], waiting: ServerAsk?) -> [Block] {
        blocks.filter { block in
            guard case .notice(let text) = block.kind else { return true }
            if text.contains(" asks before "), text.contains(". Answer it on this ") {
                return waiting.map { !text.hasPrefix($0.form.title) } ?? true
            }
            return !(text.contains(" asked before ") && [" on this Mac.", " on this PC.", " on this computer."].contains { text.hasSuffix($0) })
        }
    }
}
