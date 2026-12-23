import Foundation

/// What a thread read from here needs to say the same as it does on its computer: a call that was
/// cut off reads as that, output that is only its end says so and comes whole when asked for
/// (`tool_output`), and a turn's files open what that turn did to them (`turn_diff`).

/// The reply to `tool_output`: all of a call's output, or its last 256 KB.
nonisolated struct ToolOutput: Decodable, Hashable {
    var threadId: String
    var callId: String
    var output: String
    /// The whole output's length in bytes.
    var total: Int
}

nonisolated extension ToolCall {
    /// The most of a call's output its row comes with (`MAX_TOOL_OUTPUT` on the computer).
    static let rowOutput = 4096

    /// How the row says it went.
    enum Mark: String { case running = "Running", done = "Done", failed = "Failed", denied = "Denied", interrupted = "Interrupted" }

    var mark: Mark {
        if interrupted { return .interrupted }
        return switch status {
        case .running: .running
        case .done: .done
        case .failed: .failed
        case .denied: .denied
        }
    }

    /// Output's length as it's written: "4 KB".
    static func size(_ bytes: Int) -> String {
        ByteCountFormatter.string(fromByteCount: Int64(bytes), countStyle: .memory)
    }

    /// The line under output that is only its end; nil when it's all there. `served`: the
    /// computer says when it cuts one, and sends the whole. One from before that says nothing, so
    /// output as long as a row gets is taken for cut (less what a character cut in two took).
    func outputNote(served: Bool, on computer: String) -> String? {
        let here = output.utf8.count
        if let whole = outputLen, whole > here {
            return "The last \(Self.size(here)) of \(Self.size(whole))" + (status == .running ? " so far." : ".")
        }
        guard !served, here > Self.rowOutput - 4, here <= Self.rowOutput else { return nil }
        return "The last \(Self.size(here)). Update Trek on \(computer) to see the rest here."
    }

    /// Whether the rest can be asked for: the call is over, and its computer answers.
    func hasMoreOutput(served: Bool) -> Bool {
        served && status != .running && (outputLen ?? 0) > output.utf8.count
    }
}

nonisolated extension ToolOutput {
    /// The line over output that's too long to come whole; nil when all of it did.
    var note: String? {
        let here = output.utf8.count
        return total > here ? "The last \(ToolCall.size(here)) of \(ToolCall.size(total)). The rest is on your computer." : nil
    }
}

nonisolated extension ThreadStore {
    /// `page` with the requests answered here put back where they were: `replaced` is what the page
    /// takes the place of, and a computer that doesn't keep what was answered (an older Trek, or
    /// one started again since) sends a page without them. Each goes after the item it followed.
    static func keepingAnswered(_ replaced: [TItem], in page: [TItem]) -> [TItem] {
        let sent = Set(page.map(\.id))
        var after: [String: [TItem]] = [:]
        var last: String?
        for item in replaced {
            switch item.body {
            case .approval, .question, .plan:
                // One still waiting here was closed elsewhere: how, only the computer knows.
                if !item.isPendingRequest, !sent.contains(item.id), let last { after[last, default: []].append(item) }
            default:
                if sent.contains(item.id) { last = item.id }
            }
        }
        guard !after.isEmpty else { return page }
        return page.flatMap { [$0] + (after[$0.id] ?? []) }
    }
}

extension AppModel {
    /// All of a call's output (or as much as comes at once), or why it didn't come.
    func toolOutput(_ tid: String, call: String) async -> Result<ToolOutput, Unread> {
        await withCheckedContinuation { c in
            request(.toolOutput(threadId: tid, callId: call)) { reply in
                switch reply {
                case .toolOutput(_, let out): c.resume(returning: .success(out))
                case .error(_, _, let text): c.resume(returning: .failure(Unread(text: text)))
                default: c.resume(returning: .failure(Unread(text: "Couldn't read the output.")))
                }
            }
        }
    }

    /// What the turn whose changed files are `item` did to `path`, or why it can't be shown.
    func turnDiff(_ tid: String, item: String, path: String) async -> Result<GitDiff, Unread> {
        await withCheckedContinuation { c in
            request(.turnDiff(threadId: tid, itemId: item, path: path)) { reply in
                switch reply {
                case .gitDiff(_, let d): c.resume(returning: .success(d))
                case .error(_, _, let text): c.resume(returning: .failure(Unread(text: text)))
                default: c.resume(returning: .failure(Unread(text: "Couldn't load the diff.")))
                }
            }
        }
    }
}

/// Why something didn't come, in words to show in its place.
nonisolated struct Unread: Error, Hashable {
    var text: String
}
