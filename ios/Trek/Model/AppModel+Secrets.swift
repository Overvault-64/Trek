import SwiftUI

// Giving an agent the secret it asked for (docs/MOBILE.md, "A secret from another computer").

extension AppModel {
    /// The secret `tid`'s composer stands under: its own thread's, or the sub-agent's whose
    /// request is pinned there.
    func secretUp(over tid: String) -> SecretAsk? {
        guard let t = thread(tid) else { return nil }
        return t.secret ?? t.needsThread.flatMap { thread($0)?.secret }
    }

    /// Why `message` can't go: it puts words in a thread that waits for a secret, which may be the
    /// secret itself, typed in the wrong place. The Mac holds the same back (`asks_for_secret`),
    /// and a Trek too old to would put it in the conversation.
    func heldForSecret(_ message: ClientMessage) -> String? {
        let tid: String
        switch message {
        case .send(let id, _, _, _, _), .sendConsult(let id, _, _, _, _, _): tid = id
        case .queueAction(let id, _, _, _, let edit) where edit != nil: tid = id
        case .answer(let id, _, .plan(_, let feedback)) where !(feedback ?? "").isEmpty: tid = id
        default: return nil
        }
        return thread(tid).flatMap { t in t.secret.map { holdWords($0, in: tid, agent: t.agent.name) } }
    }

    /// What's said when a message is held back under the card for `ask`.
    func holdWords(_ ask: SecretAsk, in tid: String, agent: String) -> String {
        takesSecret(ask, in: tid) ? SecretWords.inCard : SecretWords.noMessage(ask.name, agent: agent)
    }

    /// The card for `ask` can be answered here, if only to say no.
    func takesSecret(_ ask: SecretAsk, in tid: String) -> Bool {
        !ask.requestId.isEmpty && serves(.secretAnswer, on: tid)
    }

    /// `value` nil: "Don't give it". It goes now or not at all: what couldn't go stays in the
    /// card's field, and nothing waits to be sent later.
    func answerSecret(_ entry: SecretEntry, _ ask: SecretAsk, in tid: String, declined: Bool) {
        let key = entry.request
        guard let link = link(for: tid), link.connection == .connected else { return }
        if declined {
            guard entry.decline() else { return }
        } else {
            // Nobody has said yes to this agent's provider yet: asked first, the field as it is.
            guard !entry.isEmpty, mayShare(with: sharingRecipient(thread: tid), on: link, then: { [weak self, weak entry] in
                guard let entry, entry.request == key else { return }
                self?.answerSecret(entry, ask, in: tid, declined: false)
            }) else { return }
        }
        let value = declined ? nil : entry.send()
        guard declined || value != nil else { return }
        let machine = link.name
        request(.answer(threadId: tid, requestId: ask.requestId, response: .secret(value))) { [weak self, weak entry] reply in
            // Another request's card by now: this one's answer has nothing to change there.
            guard let entry, entry.request == key else { return }
            guard case .error(_, let code, let text) = reply else {
                entry.taken(declined: declined)
                let words = declined ? SecretWords.notGiven(ask.name) : SecretWords.given(ask.name)
                AccessibilityNotification.Announcement(words).post()
                return
            }
            switch code {
            case .conflict:
                entry.forget()
                self?.show("\(ask.name) was answered already, so yours wasn’t used.")
                entry.failed("It was answered already.")
            case .dropped, .timedOut:
                entry.failed("\(machine) didn’t say it arrived. If it still asks, send it again.")
            default:
                entry.failed(text)
            }
        }
    }
}
