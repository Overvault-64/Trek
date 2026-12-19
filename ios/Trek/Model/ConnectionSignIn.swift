import AuthenticationServices
import SwiftUI

// Signing in to a connection here, on the iPhone or iPad, rather than in the browser of the
// computer it's for (`phone_sign_in`). The computer starts the sign-in and says which page to
// open and which port it comes back to; this opens it in the system's browser sheet, takes what
// comes back (`LoopbackSignIn`), and hands it to the computer, which checks it and finishes. The
// sign-in is the computer's: nothing of it is kept here, and neither the page's address nor what
// came back goes in a log.

/// A step of it (`phone_sign_in`).
nonisolated enum PhoneSignInStep: Hashable {
    /// Do this, and give me the page if it needs a sign-in.
    case begin(ConnectionAction)
    /// The page's port is taken here: the same at another.
    case anotherPort(UInt64)
    /// What the page came back with: the callback's query, as it came.
    case finish(UInt64, answer: String)
    case cancel(UInt64)

    var json: [String: Any] {
        switch self {
        case .begin(let action): ["step": "begin", "ask": action.json]
        case .anotherPort(let attempt): ["step": "another_port", "attempt": attempt]
        case .finish(let attempt, let answer): ["step": "finish", "attempt": attempt, "answer": answer]
        case .cancel(let attempt): ["step": "cancel", "attempt": attempt]
        }
    }

    var carriesSecret: Bool { if case .cancel = self { false } else { true } }
}

/// The page to open, and where it comes back to.
nonisolated struct PhoneSignInPage: Decodable, Hashable {
    var attempt: UInt64
    var url: String
    var redirect: String

    /// What it takes to open it; nil for a page that isn't one to open here: not encrypted, or
    /// not coming back to this device.
    var opens: (url: URL, port: UInt16, path: String, state: String)? {
        guard let page = URL(string: url), let back = URL(string: redirect), let host = page.host(), !host.isEmpty,
              page.user() == nil, Self.encrypted(page),
              back.scheme == "http", back.host() == "127.0.0.1", let port = back.port.flatMap(UInt16.init(exactly:)), port > 0,
              case let asked = OAuthCallback(page), asked["redirect_uri"] == redirect, let state = asked["state"]
        else { return nil }
        return (page, port, back.path(), state)
    }

    private static func encrypted(_ page: URL) -> Bool {
        if page.scheme == "https" { return true }
        #if DEBUG
        // A stand-in server, in the simulator.
        return page.scheme == "http" && page.host() == "127.0.0.1"
        #else
        return false
        #endif
    }
}

/// The reply: the connections as they are now, and the page to open or why it didn't go through.
nonisolated struct PhoneSignInReply: Decodable {
    var connections: ConnectionsList
    var page: PhoneSignInPage?
    var why: String?
}

/// How an action on a connection went.
nonisolated struct ConnectionOutcome {
    enum SignIn { case none, done, closed }
    /// The connections after it; nil when it wasn't done at all.
    var list: ConnectionsList?
    /// Why it, or its sign-in, didn't go through.
    var why: String?
    /// The sign-in here, if it came to one.
    var signIn = SignIn.none
}

nonisolated extension ConnectionAction {
    /// It can lead to a sign-in.
    var maySignIn: Bool {
        switch self {
        case .add, .signIn, .setClient, .addAccount, .retryAccount, .otherClient, .accountSignIn: true
        case .setOn(_, let on), .appOn(_, _, let on): on
        case .remove, .cancelSignIn, .signOut, .check, .setValues, .cancelAccount, .accountOn, .checkAccount, .removeAccount: false
        }
    }
}

nonisolated extension ConnectionsList {
    /// The address of the account that `before` didn't have.
    func newAccount(since before: ConnectionsList?) -> String? {
        let had = Set((before?.groups ?? []).flatMap(\.accounts).map(\.title))
        return groups.flatMap(\.accounts).map(\.title).first { !had.contains($0) }
    }

    /// Whether the page that lists them says `why` already.
    func says(_ why: String) -> Bool {
        servers.contains { $0.detail == why || $0.words == why }
            || groups.contains { g in g.adding.contains { $0.words == why } || g.accounts.contains { $0.words == why } }
    }
}

nonisolated extension ConnectionsList {
    /// The row to be at after `action` led to a sign-in that's over, named by what it does: the
    /// new account's own while it's there (it failed), else Add account in its group.
    func row(of action: ConnectionAction, since before: ConnectionsList?) -> ConnectionAction? {
        switch action {
        case .addAccount: return action
        case .retryAccount(let key), .otherClient(let key):
            let holds: (ConnectionGroup) -> Bool = { $0.adding.contains { $0.key == key } }
            if groups.contains(where: holds) { return .retryAccount(key: key) }
            return (before?.groups.first(where: holds)).map { .addAccount(group: $0.id, apps: []) }
        default: return nil
        }
    }
}

/// How an action on a connection went, in words: on screen too, unless the page says it already.
nonisolated struct ConnectionSaid: Equatable, Sendable {
    var text: String
    var error = false
    var shown = true
}

/// VoiceOver starts over when a sheet closes, and what's said or pointed at meanwhile is lost:
/// first its place, then the words.
enum AfterSheet {
    nonisolated static let place: Duration = .milliseconds(500)
    nonisolated static let words: Duration = .milliseconds(1000)

    /// Puts VoiceOver in its place.
    static func place(_ focus: @escaping () -> Void) {
        Task {
            try? await Task.sleep(for: place)
            focus()
        }
    }
}

nonisolated extension ConnectionOutcome {
    /// Why it failed, who signed in, or `said`. A page that was closed is only spoken of: whoever
    /// closed it sees that it's gone.
    func said(_ said: String?, since before: ConnectionsList?) -> ConnectionSaid? {
        if let why { return ConnectionSaid(text: why, error: true, shown: list?.says(why) != true) }
        switch signIn {
        case .done: return ConnectionSaid(text: list?.newAccount(since: before).map { "Signed in to \($0)" } ?? "Signed in")
        case .closed: return ConnectionSaid(text: "Not signed in", shown: false)
        case .none: return said.map { ConnectionSaid(text: $0) }
        }
    }
}

extension HostLink {
    /// A connection's sign-in on this machine can be finished here.
    var signsInHere: Bool { serves(.phoneSignIn) && takesSecrets }

    /// Said where a sign-in starts.
    var signInLine: String {
        signsInHere
            ? "You sign in here. \(name) keeps the sign-in, this \(ThisDevice.noun) doesn't."
            : "The sign-in opens in the browser on \(name), to finish there."
    }
}

extension AppModel {
    /// Says how `outcome` went: to VoiceOver always, on screen where the page doesn't already.
    func say(_ outcome: ConnectionOutcome, since before: ConnectionsList?, said: String? = nil) {
        guard let it = outcome.said(said, since: before) else { return }
        let wait: Duration = outcome.signIn == .none && outcome.why == nil ? .zero : AfterSheet.words
        if it.shown {
            show(it.text, error: it.error, after: wait)
        } else {
            announce(it.text, error: it.error, after: wait)
        }
    }

    /// Does `action`, with the sign-in it leads to, if any, in a browser sheet here where the
    /// computer can do that; in the computer's own browser where it can't, as ever.
    func connect(_ action: ConnectionAction, on link: HostLink, web: WebAuthenticationSession,
                 done: @escaping (ConnectionOutcome) -> Void) {
        guard link.signsInHere, action.maySignIn else {
            return connectionAction(action, on: link) { result in
                switch result {
                case .success(let after): done(ConnectionOutcome(list: after))
                case .failure(let e): done(ConnectionOutcome(why: e.message))
                }
            }
        }
        Task { done(await signInHere(action, on: link, in: LoopbackSignIn.browser(web))) }
    }

    /// How long the sheet may stay open: the computer gives up on a sign-in after five minutes.
    static let signInLimit: Duration = .seconds(290)

    func signInHere(_ action: ConnectionAction, on link: HostLink, in browser: @escaping LoopbackSignIn.Browser,
                    limit: Duration = AppModel.signInLimit) async -> ConnectionOutcome {
        var said = await step(.begin(action), on: link)
        /// The connections as they were last heard, where the next answer hasn't any: what was
        /// added stays added when the sign-in itself is lost.
        func next(_ it: PhoneSignInStep) async -> Said {
            var after = await step(it, on: link)
            after.list = after.list ?? said.list
            return after
        }
        // A port that's taken here is asked for again, at another, a few times.
        for _ in 0..<4 {
            guard let page = said.page else { return said.outcome() }
            guard let opens = page.opens else {
                return await next(.cancel(page.attempt))
                    .outcome(why: "\(link.name) sent a sign-in page that can't be opened here. Sign in on \(link.name).")
            }
            let clock = ContinuousClock.now
            let sheet = Task {
                try await LoopbackSignIn.run(in: browser, path: opens.path, state: opens.state, port: opens.port) { _ in opens.url }
            }
            let end = Task {
                try await Task.sleep(for: limit)
                sheet.cancel()
            }
            defer { end.cancel() }
            do {
                let back = try await sheet.value
                let answer = back.query(percentEncoded: true) ?? ""
                return await next(.finish(page.attempt, answer: answer)).outcome(.done)
            } catch is LoopbackSignIn.PortTaken {
                said = await next(.anotherPort(page.attempt))
            } catch {
                let after = await next(.cancel(page.attempt))
                if clock.duration(to: .now) >= limit {
                    return after.outcome(why: "The sign-in wasn't finished within five minutes. Try again.")
                }
                return error is CancellationError ? after.outcome(.closed) : after.outcome(why: error.localizedDescription)
            }
        }
        if let page = said.page { said = await next(.cancel(page.attempt)) }
        return said.outcome(why: "Another app on this \(ThisDevice.noun) is in the way of the sign-in. Close it and try again.")
    }

    private struct Said {
        var list: ConnectionsList?
        var page: PhoneSignInPage?
        var why: String?
        /// How it went isn't known: the connection went before the answer came.
        var unheard = false

        func outcome(_ signIn: ConnectionOutcome.SignIn = .none) -> ConnectionOutcome {
            ConnectionOutcome(list: list, why: signIn == .closed ? nil : why, signIn: unheard ? .none : signIn)
        }
        func outcome(why: String) -> ConnectionOutcome { ConnectionOutcome(list: list, why: why) }
    }

    /// One step, once the link is up: after a trip to a password manager it's being made again
    /// when the sheet comes back, and what's secret isn't held for it.
    private func step(_ step: PhoneSignInStep, on link: HostLink) async -> Said {
        let tries = if case .begin = step { 40 } else { 120 }
        for _ in 0..<tries where link.connection != .connected {
            if case .unauthorized = link.connection { break }
            if case .identityChanged = link.connection { break }
            try? await Task.sleep(for: .milliseconds(250))
        }
        switch await answer(to: .phoneSignIn(step), on: link) {
        case .phoneSignIn(_, let reply):
            return Said(list: reply.connections, page: reply.page, why: reply.why)
        case .error(_, let code, let text):
            // It went, and how it ended is in the connections.
            if code == .dropped, case .finish = step, case .connections(_, let list) = await answer(to: .connections, on: link) {
                return Said(list: list, unheard: true)
            }
            return Said(why: text)
        default:
            return Said(why: "\(link.name) didn't answer.")
        }
    }

    private func answer(to message: ClientMessage, on link: HostLink) async -> ServerMessage {
        await withCheckedContinuation { c in
            request(message, on: link) { c.resume(returning: $0) }
        }
    }
}
