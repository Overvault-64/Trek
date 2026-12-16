import Foundation
import JavaScriptCore
import Synchronization

/// What a finished block draws.
nonisolated struct VizDrawn: Equatable, Sendable {
    var viz: Visualization
    /// What was left out or drawn another way: one quiet line under the picture.
    var notes: [String] = []
    /// Text cut to fit, with the whole of it.
    var whole: [String: String] = [:]
    /// The block as it was written.
    var source: String
}

/// Reads a finished `trek-viz` block as a picture. There is always one: what the strict reader
/// refuses (`VizParse.parse`) is repaired, drawn in part, drawn as another type, listed or, at the
/// last, shown as its own text.
///
/// That forgiving half is the web remote's, `viz-read.js`, run here as it is rather than written a
/// third time in Swift: the same block then draws the same picture on the phone, in the browser and
/// (by `fixtures/viz-broken.json`) on the Mac. It is a pure function from text to JSON; the context
/// it runs in has no page, no network and no way back into the app. `Resources/viz-read.js` is the
/// web's own file, kept the same by script/site/test/viz.test.mjs.
nonisolated enum VizRead {
    static func read(_ payload: String) -> VizDrawn {
        if let viz = try? VizParse.parse(payload) { return VizDrawn(viz: viz, source: payload) }
        return Salvager.shared.withLock { $0.salvage(payload) } ?? plain(payload)
    }

    /// A tutor's question block as words to read: the question and its options, never its answer.
    static func questionWords(_ data: String) -> String {
        Salvager.shared.withLock { $0.questionWords(data) } ?? "*A question was here, but it couldn’t be read.*"
    }

    /// The block's own text, for when nothing else could be made of it.
    static func plain(_ payload: String) -> VizDrawn {
        let text = String(payload.trimmingCharacters(in: .whitespacesAndNewlines).prefix(4000))
        let json = JSONValue.string(payload)
        return VizDrawn(viz: Visualization(title: "", summary: "", content: .plain(text: text), json: json),
                        notes: text.isEmpty ? ["This block is empty"] : [], source: payload)
    }
}

/// The script, loaded the first time a block needs it and only used under `shared`'s lock.
private nonisolated final class Salvager: @unchecked Sendable {
    static let shared = Mutex(Salvager())

    private let run: JSValue? = {
        guard let url = Bundle.main.url(forResource: "viz-read", withExtension: "js"),
              let module = try? String(contentsOf: url, encoding: .utf8),
              let context = JSContext() else { return nil }
        // A module's exports are a script's globals; it imports nothing.
        context.evaluateScript(("\n" + module).replacingOccurrences(of: "\nexport ", with: "\n"))
        return context.evaluateScript("(payload) => { const { viz, notes, whole } = salvage(payload); return JSON.stringify({ viz, notes, whole }); }")
    }()

    func questionWords(_ data: String) -> String? {
        defer { run?.context.exception = nil }
        guard let said = run?.context.evaluateScript("questionWords")?.call(withArguments: [data]), said.isString else { return nil }
        return said.toString()
    }

    func salvage(_ payload: String) -> VizDrawn? {
        defer { run?.context.exception = nil }
        guard let text = run?.call(withArguments: [payload])?.toString(), run?.context.exception == nil,
              let root = try? JSONReader.parse(text), case .object(let members) = root else { return nil }
        func member(_ key: String) -> JSONValue? { members.first { $0.key == key }?.value }
        func strings(_ value: JSONValue?) -> [String] {
            guard case .array(let items)? = value else { return [] }
            return items.compactMap { if case .string(let s) = $0.value { s } else { nil } }
        }
        guard let json = member("viz"), let viz = try? VizParse.salvaged(json) else { return nil }
        var whole: [String: String] = [:]
        if case .array(let pairs)? = member("whole") {
            for pair in pairs {
                let both = strings(pair.value)
                if both.count == 2 { whole[both[0]] = whole[both[0]] ?? both[1] }
            }
        }
        return VizDrawn(viz: viz, notes: strings(member("notes")), whole: whole, source: payload)
    }
}
