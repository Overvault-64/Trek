import Foundation
import Testing
import UIKit
@testable import Trek

/// A connection's sign-in on this device: the steps the computer is sent, what comes back to the
/// port it named, and every way it can end. The computer and the browser are stand-ins, the port
/// is real. Codes and states are made up as each test runs.
@MainActor
struct ConnectionSignInTests {
    /// The computer: answers each step, and keeps what it was sent.
    private final class StandInMac: Backend {
        var onMessage: ((ServerMessage) -> Void)?
        var onState: ((ConnectionState) -> Void)?
        weak var link: HostLink?
        private(set) var steps: [PhoneSignInStep] = []
        private(set) var others: [String] = []
        var answers: (PhoneSignInStep) -> ServerMessage = { _ in .phoneSignIn(re: nil, PhoneSignInReply(connections: ConnectionsList())) }

        func start() {}
        func wake() {}
        func stop() {}
        func send(_ message: ClientMessage, id: String?) -> Bool {
            guard link?.connection == .connected else { return false }
            var reply = ServerMessage.connections(re: nil, ConnectionsList(servers: [ConnectionSignInTests.row]))
            if case .phoneSignIn(let step) = message {
                steps.append(step)
                reply = answers(step)
            } else {
                others.append(message.json(id: nil)["type"] as? String ?? "")
            }
            Task { self.link?.reply(id, reply) }
            return true
        }
    }

    nonisolated static var row: ConnectionRow {
        ConnectionRow(name: "notion", entry: "notion", title: "Notion", summary: nil, remote: true, on: true,
                      state: .connected, words: "Connected", next: ConnectionStep(kind: "sign_out"))
    }

    private static func made() -> String { UUID().uuidString }
    private static let pin = Transport.tls(.full(String(repeating: "ab", count: 32)))

    private func setUp(_ transport: Transport = pin, serves: Bool = true) -> (AppModel, HostLink, StandInMac) {
        let mac = StandInMac()
        let link = HostLink(paired: PairedMac(address: "10.0.0.2:7420", token: "t", hostName: "Studio", hostId: "studio", transport: transport),
                            backend: mac)
        mac.link = link
        link.connection = .connected
        link.features = serves ? [MacFeature.connections.rawValue, MacFeature.phoneSignIn.rawValue] : [MacFeature.connections.rawValue]
        link.after = { _, _ in }
        let model = AppModel(drafts: DraftStore(url: nil))
        model.links = [link]
        return (model, link, mac)
    }

    /// A port nobody listens at.
    private static func free() async throws -> UInt16 {
        let l = LoopbackListener(path: "/", then: LoopbackSignIn.closing) { _ in true }
        let port = try await l.start()
        l.stop()
        try await Task.sleep(for: .milliseconds(200))
        return port
    }

    private static func page(_ port: UInt16, _ state: String, attempt: UInt64 = 7, base: String = "https://auth.example.com/authorize") -> PhoneSignInPage {
        let back = "http://127.0.0.1:\(port)/callback"
        return PhoneSignInPage(attempt: attempt, url: "\(base)?client_id=c&redirect_uri=\(back.replacingOccurrences(of: ":", with: "%3A").replacingOccurrences(of: "/", with: "%2F"))&state=\(state)",
                               redirect: back)
    }

    private static func said(_ page: PhoneSignInPage? = nil, why: String? = nil) -> ServerMessage {
        .phoneSignIn(re: nil, PhoneSignInReply(connections: ConnectionsList(servers: [row]), page: page, why: why))
    }

    /// What a browser does with the page's answer: asks this device's port for it.
    @discardableResult
    nonisolated private static func visit(_ port: UInt16, _ query: String) async throws -> Int {
        let session = URLSession(configuration: .ephemeral)
        let (_, r) = try await session.data(for: URLRequest(url: URL(string: "http://127.0.0.1:\(port)/callback?\(query)")!, timeoutInterval: 5),
                                            delegate: StayPut())
        return (r as? HTTPURLResponse)?.statusCode ?? 0
    }

    // MARK: The steps

    @Test func theStepsAreWhatTheMacTakes() throws {
        let begin = ClientMessage.phoneSignIn(.begin(.addAccount(group: "google", apps: ["gmail"]))).json(id: "4")
        #expect(begin["type"] as? String == "phone_sign_in" && begin["step"] as? String == "begin" && begin["id"] as? String == "4")
        let ask = try #require(begin["ask"] as? [String: Any])
        #expect(ask["action"] as? String == "add_account" && ask["group"] as? String == "google" && ask["apps"] as? [String] == ["gmail"])
        let finish = ClientMessage.phoneSignIn(.finish(7, answer: "code=c&state=s")).json(id: nil)
        #expect(finish["step"] as? String == "finish" && finish["attempt"] as? UInt64 == 7 && finish["answer"] as? String == "code=c&state=s")
        #expect(ClientMessage.phoneSignIn(.anotherPort(7)).json(id: nil)["step"] as? String == "another_port")
        #expect(ClientMessage.phoneSignIn(.cancel(7)).json(id: nil)["step"] as? String == "cancel")
        // Never kept for later, never over a link that isn't encrypted.
        for step in [PhoneSignInStep.begin(.signIn("notion")), .finish(7, answer: "code=c"), .anotherPort(7)] {
            #expect(ClientMessage.phoneSignIn(step).carriesSecret && !HostLink.waits(.phoneSignIn(step)))
        }
    }

    @Test func theMacsReplyIsRead() throws {
        let json = #"{"type":"phone_sign_in","re":"4","connections":{"servers":[],"groups":[]},"page":{"attempt":9,"url":"https://a.example.com/?state=s&redirect_uri=http%3A%2F%2F127.0.0.1%3A50123%2Fcallback","redirect":"http://127.0.0.1:50123/callback"}}"#
        guard case .phoneSignIn(let re, let reply) = try ServerMessage.decode(Data(json.utf8)) else {
            Issue.record("not read")
            return
        }
        #expect(re == "4" && reply.why == nil)
        let opens = try #require(reply.page?.opens)
        #expect(opens.port == 50123 && opens.path == "/callback" && opens.state == "s")
    }

    @Test func onlyAnEncryptedPageThatComesBackHereOpens() {
        func opens(_ url: String, _ redirect: String = "http://127.0.0.1:50123/callback") -> Bool {
            PhoneSignInPage(attempt: 1, url: url, redirect: redirect).opens != nil
        }
        let back = "redirect_uri=http%3A%2F%2F127.0.0.1%3A50123%2Fcallback"
        #expect(opens("https://a.example.com/o?state=s&\(back)"))
        #expect(!opens("http://a.example.com/o?state=s&\(back)"), "in the open")
        #expect(!opens("https://a.example.com/o?\(back)"), "no state to know the answer by")
        #expect(!opens("https://a.example.com/o?state=s&redirect_uri=https%3A%2F%2Felsewhere.example.com"), "it goes elsewhere")
        #expect(!opens("https://a.example.com/o?state=s&\(back)", "http://10.0.0.9:50123/callback"))
        #expect(!opens("https://someone@a.example.com/o?state=s&\(back)"))
        #expect(!opens("trek://pair?state=s&\(back)"))
    }

    // MARK: The whole way

    @Test func itSignsInHereAndTheMacGetsWhatCameBack() async throws {
        let (model, link, mac) = setUp()
        let port = try await Self.free(), state = Self.made(), code = Self.made()
        mac.answers = { step in if case .begin = step { Self.said(Self.page(port, state)) } else { Self.said() } }
        let went = await model.signInHere(.signIn("notion"), on: link, in: { page, scheme in
            #expect(page.scheme == "https" && scheme == LoopbackSignIn.scheme)
            // Another's answer, and a request for something else, change nothing.
            let theirs = try await Self.visit(port, "code=x&state=theirs")
            let mine = try await Self.visit(port, "code=\(code)&state=\(state)&scope=a%20b")
            #expect(theirs == 404 && mine == 302)
        })
        #expect(went.signIn == .done && went.why == nil && went.list?.servers.first?.name == "notion")
        #expect(mac.steps == [.begin(.signIn("notion")), .finish(7, answer: "code=\(code)&state=\(state)&scope=a%20b")])
    }

    @Test func whatTheMacSaysOfItIsSaid() async throws {
        let (model, link, mac) = setUp()
        let port = try await Self.free(), state = Self.made()
        let why = "That's club@example.com. Sign in as maya@example.com."
        mac.answers = { step in if case .begin = step { Self.said(Self.page(port, state)) } else { Self.said(why: why) } }
        let went = await model.signInHere(.accountSignIn("gmail"), on: link, in: { _, _ in
            try await Self.visit(port, "error=access_denied&state=\(state)")
        })
        #expect(went.why == why)
        model.say(went, since: nil)
        #expect(model.toast?.text == why)
    }

    @Test func closingTheSheetEndsItOnTheMacAndSaysNothing() async throws {
        let (model, link, mac) = setUp()
        let port = try await Self.free()
        mac.answers = { step in if case .begin = step { Self.said(Self.page(port, "s")) } else { Self.said() } }
        let went = await model.signInHere(.signIn("notion"), on: link, in: { _, _ in throw CancellationError() })
        #expect(went.signIn == .closed && went.why == nil)
        #expect(mac.steps.last == .cancel(7))
        model.say(went, since: nil)
        #expect(model.toast == nil)
    }

    @Test func itDoesntStayOpenForEver() async throws {
        let (model, link, mac) = setUp()
        let port = try await Self.free()
        mac.answers = { step in if case .begin = step { Self.said(Self.page(port, "s")) } else { Self.said() } }
        let went = await model.signInHere(.signIn("notion"), on: link, in: { _, _ in try await Task.sleep(for: .seconds(60)) },
                                          limit: .milliseconds(300))
        #expect(went.why?.contains("five minutes") == true)
        #expect(mac.steps.last == .cancel(7))
        // And its port is let go.
        try await Task.sleep(for: .milliseconds(1200))
        let next = LoopbackListener(path: "/callback", then: LoopbackSignIn.closing) { _ in true }
        #expect(try await next.start(on: port) == port)
        next.stop()
    }

    @Test func aPortThatsTakenIsAskedForAgainAtAnother() async throws {
        let (model, link, mac) = setUp()
        let other = LoopbackListener(path: "/", then: LoopbackSignIn.closing) { _ in true }
        let taken = try await other.start()
        defer { other.stop() }
        let port = try await Self.free()
        mac.answers = { step in
            switch step {
            case .begin: Self.said(Self.page(taken, "first"))
            case .anotherPort: Self.said(Self.page(port, "second", attempt: 8))
            default: Self.said()
            }
        }
        let went = await model.signInHere(.signIn("notion"), on: link, in: { page, _ in
            #expect(OAuthCallback(page)["state"] == "second", "the first page was never opened")
            try await Self.visit(port, "code=c&state=second")
        })
        #expect(went.signIn == .done)
        #expect(mac.steps == [.begin(.signIn("notion")), .anotherPort(7), .finish(8, answer: "code=c&state=second")])

        // Every one taken: it ends, rather than going round for ever.
        mac.answers = { step in if case .cancel = step { Self.said() } else { Self.said(Self.page(taken, "s")) } }
        let stuck = await model.signInHere(.signIn("notion"), on: link, in: { _, _ in Issue.record("nothing to open") })
        #expect(stuck.why != nil && stuck.signIn == .none)
        #expect(mac.steps.last == .cancel(7))
    }

    /// The trip to a password manager: iOS takes the port and the link drops; both come back.
    @Test func aTripToAnotherAppDoesntLoseIt() async throws {
        let (model, link, mac) = setUp()
        let port = try await Self.free(), state = Self.made()
        mac.answers = { step in if case .begin = step { Self.said(Self.page(port, state)) } else { Self.said() } }
        let went = await model.signInHere(.signIn("notion"), on: link, in: { _, _ in
            link.connection = .offline("Away")
            NotificationCenter.default.post(name: UIApplication.willEnterForegroundNotification, object: nil)
            try await Task.sleep(for: .seconds(1))
            try await Self.visit(port, "code=c&state=\(state)")
            Task {
                try? await Task.sleep(for: .milliseconds(700))
                link.connection = .connected
            }
        })
        #expect(went.signIn == .done && went.why == nil)
        #expect(mac.steps.last == .finish(7, answer: "code=c&state=\(state)"))
    }

    /// The link went after the answer did: how it ended is in the connections, asked for again.
    @Test func anAnswerThatWentIsntSentTwice() async throws {
        let (model, link, mac) = setUp()
        let port = try await Self.free()
        mac.answers = { step in
            if case .begin = step { Self.said(Self.page(port, "s")) } else { .error(re: nil, code: .dropped, message: "The connection dropped.") }
        }
        let went = await model.signInHere(.signIn("notion"), on: link, in: { _, _ in try await Self.visit(port, "code=c&state=s") })
        #expect(went.list != nil && went.why == nil && went.signIn == .none)
        #expect(mac.steps.count == 2 && mac.others == ["connections"])
    }

    /// What was added when it began stays added, also when the answer is refused or lost.
    @Test func theConnectionsAreKeptWhenTheEndIsLost() async throws {
        let (model, link, mac) = setUp()
        let port = try await Self.free()
        mac.answers = { step in
            if case .begin = step { Self.said(Self.page(port, "s")) } else { .error(re: nil, code: .notFound, message: "That sign-in is over. Start it again.") }
        }
        let went = await model.signInHere(.add(entryId: "notion", values: []), on: link, in: { _, _ in try await Self.visit(port, "code=c&state=s") })
        #expect(went.why == "That sign-in is over. Start it again." && went.signIn != .closed)
        #expect(went.list?.servers.first?.name == "notion")
    }

    @Test func whatNeedsNoPageIsJustDone() async throws {
        let (model, link, mac) = setUp()
        // Turned on with its sign-in still good, or one that gives a code to enter.
        let went = await model.signInHere(.setOn("notion", true), on: link, in: { _, _ in Issue.record("nothing to open") })
        #expect(went.list != nil && went.signIn == .none && went.why == nil)
        // Refused before it began.
        mac.answers = { _ in .error(re: nil, code: .conflict, message: "It's being signed in to already. Cancel that first.") }
        let no = await model.signInHere(.signIn("notion"), on: link, in: { _, _ in Issue.record("nothing to open") })
        #expect(no.list == nil && no.why == "It's being signed in to already. Cancel that first.")
        // A page that isn't one to open here: the Mac is told it's over.
        mac.answers = { step in if case .begin = step { Self.said(Self.page(50123, "s", base: "http://auth.example.com/")) } else { Self.said() } }
        let odd = await model.signInHere(.signIn("notion"), on: link, in: { _, _ in Issue.record("nothing to open") })
        #expect(odd.why?.contains("Studio") == true)
        #expect(mac.steps.last == .cancel(7))
    }

    // MARK: Where it can't

    @Test func anOlderTrekAndAPlainLinkDoAsTheyDid() {
        let (_, old, _) = setUp(serves: false)
        #expect(!old.signsInHere && old.signInLine.contains("browser on Studio"))
        let (_, plain, _) = setUp(.plain)
        #expect(!plain.signsInHere && plain.signInLine.contains("browser on Studio"))
        let (_, link, _) = setUp()
        #expect(link.signsInHere && !link.signInLine.contains("browser"))
    }

    /// Asked all the same over a plain link, none of it goes.
    @Test func nothingOfItGoesOverAPlainLink() async {
        let (model, link, mac) = setUp(.plain)
        let went = await model.signInHere(.signIn("notion"), on: link, in: { _, _ in Issue.record("nothing to open") })
        #expect(went.why?.contains("encrypt") == true)
        #expect(mac.steps.isEmpty)
    }

    @Test func onlyWhatCanSignInBeginsOne() {
        #expect(ConnectionAction.addAccount(group: "google", apps: []).maySignIn)
        #expect(ConnectionAction.appOn("gmail", entryId: "googledrive", true).maySignIn)
        #expect(!ConnectionAction.appOn("gmail", entryId: "googledrive", false).maySignIn)
        #expect(!ConnectionAction.remove("notion").maySignIn && !ConnectionAction.removeAccount("gmail").maySignIn)
        #expect(!ConnectionAction.cancelSignIn("notion").maySignIn)
    }

    @Test func theOtherClientIsOfferedInTheMacsWords() throws {
        let json = #"{"type":"connections","servers":[],"groups":[{"id":"google","name":"Google","can_add":true,"adding":[{"key":"google+1","words":"Its page was closed before you signed in.","failed":true,"other_client":"Sign in as Trek instead"}]}]}"#
        guard case .connections(_, let list) = try ServerMessage.decode(Data(json.utf8)) else {
            Issue.record("not read")
            return
        }
        let row = try #require(list.groups.first?.adding.first)
        #expect(row.otherClient == "Sign in as Trek instead")
        let action = ConnectionAction.otherClient(key: row.key)
        #expect(action.maySignIn && action.json["action"] as? String == "other_client" && action.json["key"] as? String == "google+1")
    }

    @Test func theNewAccountIsNamedByItsAddress() {
        func list(_ who: [String]) -> ConnectionsList {
            ConnectionsList(groups: [ConnectionGroup(id: "google", name: "Google", accounts: who.map {
                ConnectionAccount(name: $0, title: $0, on: true, state: .connected, next: ConnectionStep(kind: "none"))
            })])
        }
        let (model, _, _) = setUp()
        let before = list(["maya@example.com"])
        model.say(ConnectionOutcome(list: list(["maya@example.com", "club@example.com"]), signIn: .done), since: before)
        #expect(model.toast?.text == "Signed in to club@example.com")
    }

    /// VoiceOver hears how it went even where the page says it, or nothing on screen does.
    @Test func howItWentIsAlwaysSpoken() {
        let why = "You picked maya@example.com in the browser."
        let failed = ConnectionsList(groups: [ConnectionGroup(id: "google", name: "Google",
                                                              adding: [ConnectionAdding(key: "google+1", words: why, failed: true)])])
        #expect(ConnectionOutcome(list: failed, why: why).said(nil, since: nil) == ConnectionSaid(text: why, error: true, shown: false))
        #expect(ConnectionOutcome(why: why).said(nil, since: nil) == ConnectionSaid(text: why, error: true))
        #expect(ConnectionOutcome(signIn: .closed).said(nil, since: nil) == ConnectionSaid(text: "Not signed in", shown: false))
        #expect(ConnectionOutcome().said(nil, since: nil) == nil)
    }

    /// VoiceOver goes on where it was: at the new account that failed, or at Add account.
    @Test func voiceOverStaysAtItsRow() {
        let failed = ConnectionsList(groups: [ConnectionGroup(id: "google", name: "Google",
                                                              adding: [ConnectionAdding(key: "google+1", words: "", failed: true)])])
        let over = ConnectionsList(groups: [ConnectionGroup(id: "google", name: "Google")])
        let add = ConnectionAction.addAccount(group: "google", apps: [])
        #expect(failed.row(of: .otherClient(key: "google+1"), since: failed) == .retryAccount(key: "google+1"))
        #expect(over.row(of: .retryAccount(key: "google+1"), since: failed) == add)
        #expect(over.row(of: add, since: failed) == add)
        #expect(over.row(of: .signIn("notion"), since: failed) == nil)
    }
}
