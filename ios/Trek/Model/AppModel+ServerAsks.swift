import SwiftUI

// Answering what a remote server asks before it does something (docs/MOBILE.md, "What a server
// asks"). Only a tap on the card does it: no intent, widget or notification has a way to.

extension AppModel {
    /// What the person picked or filled in (`nil`: the card closed, and nothing is done). It goes now
    /// or not at all: a yes isn't kept to be sent later, when it may be about something else.
    func answerServer(_ ask: ServerAsk, in tid: String, _ given: [String: ServerValue]?, refused: @escaping (String) -> Void) {
        guard let link = link(for: tid), link.connection == .connected else {
            return refused("\(AppModel.notConnected(link(for: tid))) Answer once it’s back.")
        }
        let answer = given.map(ask.form.answer)
        request(.answer(threadId: tid, requestId: ask.requestId, response: .server(answer))) { [weak self] reply in
            guard case .error(_, let code, let text) = reply else { return }
            switch code {
            case .conflict, .notFound:
                self?.show("It was answered already, so yours wasn’t used.")
            case .dropped, .timedOut:
                refused("\(link.name) didn’t say it arrived. If it still asks, answer it again.")
            default:
                refused(text)
            }
        }
    }
}
