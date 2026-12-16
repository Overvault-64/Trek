import Foundation
import Observation
import UIKit

/// What's typed into a secret's card, held in memory alone and let go of as soon as it can be:
/// once the computer has it, when the card goes, and when the app has been away for a while. It's
/// never a draft, never waits in a queue, and is read by nothing but the card and the one message
/// that takes it.
@Observable
final class SecretEntry {
    enum Phase: Equatable {
        case typing
        case sending
        /// The computer has it: one quiet line till the card goes.
        case given
        case declined
    }

    /// The request it's for, with its thread (two threads number theirs alike).
    private(set) var request: AnyHashable?
    private(set) var value = ""
    private(set) var phase: Phase = .typing
    /// Why it didn't go, or where what was typed went: said under the field.
    private(set) var note: String?
    /// The eye: what's typed shows as it is. Off until asked for.
    var shown = false
    /// It came by the Paste button: the clipboard's count then, so the copy there can go too.
    @ObservationIgnored private var pasted: Int?
    /// The clipboard, as the card uses it (a test has its own).
    @ObservationIgnored var clipboard = Clipboard()
    /// Ends the wait while the app is away.
    @ObservationIgnored private var away: Task<Void, Never>?
    @ObservationIgnored var rest: (TimeInterval) async -> Void = { try? await Task.sleep(for: .seconds($0)) }

    /// How long what's typed outlasts the app being left: time to fetch a key from another app and
    /// come back. iOS stops an app about 30 seconds after it's left, and nothing can be cleared
    /// after that.
    static let keptAway: TimeInterval = 25

    struct Clipboard {
        var count: () -> Int = { UIPasteboard.general.changeCount }
        var empty: () -> Void = { UIPasteboard.general.items = [] }
    }

    /// As it goes: a key copied with a space or a line's end around it is still the key (the Mac
    /// trims it too).
    var trimmed: String { value.trimmingCharacters(in: .whitespacesAndNewlines) }
    var isEmpty: Bool { trimmed.isEmpty }
    /// How many lines it has: a whole key file is shown as one thing, not in a one-line field,
    /// which would take its line breaks out.
    var lines: Int { trimmed.split(omittingEmptySubsequences: false, whereSeparator: \.isNewline).count }
    var wasPasted: Bool { pasted != nil }

    func type(_ text: String) {
        guard phase == .typing, text != value else { return }
        // Something else by now: what was pasted stays on the clipboard, as anything else there.
        if text.trimmingCharacters(in: .whitespacesAndNewlines) != trimmed { pasted = nil }
        value = text
        note = nil
        if text.isEmpty { shown = false }
    }

    func paste(_ text: String) {
        guard phase == .typing else { return }
        let text = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else { return }
        value = text
        note = nil
        pasted = clipboard.count()
    }

    /// Send was tapped: what goes, or nil when there's nothing to send.
    func send() -> SecretValue? {
        guard phase == .typing, !isEmpty else { return nil }
        phase = .sending
        shown = false
        note = nil
        return SecretValue(trimmed)
    }

    func decline() -> Bool {
        guard phase == .typing else { return false }
        phase = .sending
        shown = false
        note = nil
        return true
    }

    /// What empties the clipboard of a pasted secret once it's given, unless something else was
    /// copied since. Taken as it's sent: the field may be cleared, or the card gone, by the time
    /// the computer answers.
    func clipboardTidy() -> () -> Void {
        guard let pasted else { return {} }
        return { [clipboard] in if clipboard.count() == pasted { clipboard.empty() } }
    }

    /// The computer took it (or the no): gone from here.
    func taken(declined: Bool) {
        forget()
        phase = declined ? .declined : .given
    }

    /// It didn't go, or no one knows that it did: what was typed stays, with why.
    func failed(_ why: String) {
        guard phase == .sending else { return }
        phase = .typing
        note = why
    }

    /// Lets go of what's typed.
    func forget() {
        value = ""
        shown = false
        pasted = nil
        note = nil
    }

    /// The card is for `next` now, or (nil) gone. What was typed goes with the old one. True when
    /// something typed went unsent, so it can be said.
    @discardableResult
    func moved(to next: AnyHashable?) -> Bool {
        guard next != request else { return false }
        let lost = phase == .typing && !isEmpty
        forget()
        phase = .typing
        request = next
        return lost
    }

    /// The app was left: what's typed stops showing at once, and goes if nobody comes back soon.
    func left() {
        shown = false
        guard !value.isEmpty, away == nil else { return }
        let done = BackgroundWork.begin("Trek: let go of a typed secret") { [weak self] in self?.expired() }
        away = Task { [weak self, rest] in
            await rest(Self.keptAway)
            if !Task.isCancelled { self?.expired() }
            done()
        }
    }

    func back() {
        away?.cancel()
        away = nil
    }

    private func expired() {
        guard !value.isEmpty else { return }
        forget()
        note = "What you typed was cleared while Trek was in the background."
    }
}
