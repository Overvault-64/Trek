import AuthenticationServices
import Foundation

// Signing in to a service with the browser (OAuth with PKCE, a public client, no secret): Hugging
// Face, Kilo and NanoGPT. OpenRouter's (`OpenRouterSignIn`) and ChatGPT's (`ChatGPT.swift`) are
// their own. Each is the service's documented way in for any app; Trek asks as itself.

/// A sign-in kept on this device: whose it is, and what renews it. Its token is also where every
/// key is (`PhoneKeys`, the same name), which is what a turn sends.
nonisolated struct SignInRecord: Codable, Equatable, Sendable {
    /// Who it is, as the service says; nil where it doesn't.
    var name: String?
    var token: String
    var refresh: String? = nil
    var expires: Date? = nil
    /// The service's own id for the account: signing in to the same one again is that one.
    var subject: String? = nil
    /// A second token, for reading the account (Kilo's).
    var profile: String? = nil
    /// The client the service made for this sign-in (NanoGPT's), to end it with.
    var client: String? = nil
    /// It ended: no token, and the row stays to sign in to again.
    var ended: Bool? = nil
}

/// What a renewal can end in besides a token.
nonisolated enum SignInFailure: Error {
    /// The service won't have this sign-in any more.
    case ended
    /// The request may have been taken and its answer lost: asking with the same renewal token
    /// again could end the whole sign-in, so it isn't.
    case lost
}

/// A service signed in to with the browser at a page that comes back to this app at 127.0.0.1.
nonisolated protocol SignInService: Sendable {
    var id: String { get }
    var name: String { get }
    func page(_ attempt: SignInAttempt) -> URL
    /// Trades the code for a token and asks whose it is.
    func finish(_ attempt: SignInAttempt, code: String, session: URLSession) async throws -> SignInRecord
    func renew(_ record: SignInRecord, session: URLSession) async throws -> SignInRecord
    /// Ends the sign-in at the service. False when it couldn't be, or it takes no such request
    /// (Hugging Face): then the user is told where to.
    func revoke(_ record: SignInRecord, session: URLSession) async -> Bool
    /// What the callback must say besides the state.
    func checks(_ callback: OAuthCallback) -> Bool
}

nonisolated extension SignInService {
    func renew(_ record: SignInRecord, session: URLSession) async throws -> SignInRecord { throw SignInFailure.ended }
    func revoke(_ record: SignInRecord, session: URLSession) async -> Bool { false }
    func checks(_ callback: OAuthCallback) -> Bool { true }

    var refused: PhoneProviderError { PhoneProviderError(message: "\(name) didn't accept the sign-in. Try again.") }
    func unanswered(_ status: Int) -> PhoneProviderError {
        PhoneProviderError(message: "\(name) didn't answer the sign-in (\(status)). Try again in a moment.")
    }
}

/// One try at signing in.
nonisolated struct SignInAttempt: Sendable {
    static let callbackPath = "/callback"
    let service: any SignInService
    var verifier: String
    var state: String
    /// Set once the listener has its port.
    var redirect = ""

    init(_ service: any SignInService) throws {
        self.service = service
        verifier = try OpenRouterSignIn.random(48)
        state = try OpenRouterSignIn.random(24)
    }

    static func redirect(port: UInt16) -> String { "http://127.0.0.1:\(port)\(callbackPath)" }

    func url() -> URL { service.page(self) }

    /// The code in the callback, when it answers this sign-in.
    func code(_ callback: URL) throws -> String {
        let values = OAuthCallback(callback)
        guard values["state"] == state else { throw PhoneProviderError(message: "That answer was for another sign-in. Try again.") }
        if let error = values["error"] {
            throw PhoneProviderError(message: error == "access_denied" ? "\(service.name) wasn't connected: the request was declined."
                                     : "\(service.name) didn't finish the sign-in. \(values["error_description"] ?? "Try again.")")
        }
        guard service.checks(values) else { throw PhoneProviderError(message: "That answer didn't come from \(service.name), so Trek didn't use it.") }
        guard let code = values["code"] else { throw PhoneProviderError(message: "\(service.name) didn't finish the sign-in. Try again.") }
        return code
    }
}

nonisolated enum SignIns {
    static let services: [any SignInService] = [HuggingFace.service, KiloSignIn(), NanoGPTSignIn()]
    static func service(_ provider: String) -> (any SignInService)? { services.first { $0.id == provider } }

    private static let box = KeychainBox(service: "dev.trek.TrekMobile.sign-ins")
    /// The first Hugging Face account is where it was before there could be several.
    private static func place(_ name: String) -> (KeychainBox, String) {
        name == HuggingFace.id ? (HuggingFace.box, "account") : (box, name)
    }

    static func record(_ name: String) -> SignInRecord? {
        let (box, item) = place(name)
        guard let r: SignInRecord = box.read(item) else { return nil }
        // Before a pasted token took its record away, one could be left behind here.
        if name == HuggingFace.id, r.ended != true, PhoneKeys.key(name) != r.token { return nil }
        return r
    }

    static func names() -> Set<String> {
        Set(box.names() + (record(HuggingFace.id) == nil ? [] : [HuggingFace.id]))
    }

    @discardableResult
    static func write(_ r: SignInRecord, _ name: String) -> Bool {
        let (box, item) = place(name)
        return box.write(r, item)
    }

    @discardableResult
    static func forget(_ name: String) -> Bool {
        let (box, item) = place(name)
        return box.remove(item)
    }

    /// Ends `attempt` with the callback it got and keeps the sign-in: on the account already here
    /// that it turned out to be, on `again` (the account being signed in to again), or as a new
    /// one. Answers with the account's name.
    static func finish(_ attempt: SignInAttempt, callback: URL, again: String? = nil, session: URLSession = .accounts) async throws -> String {
        let r = try await attempt.service.finish(attempt, code: attempt.code(callback), session: session)
        return try keep(r, provider: attempt.service.id, again: again)
    }

    static func keep(_ r: SignInRecord, provider: String, again: String? = nil) throws -> String {
        let taken = PhoneKeys.names().union(names()).filter { AccountKey.base($0) == provider }
        let same = taken.first { name in
            guard let old = record(name) else { return false }
            if let a = old.subject, let b = r.subject { return a == b }
            return old.name != nil && old.name == r.name
        }
        // Signed in to another account than the one asked for: that one is left as it is.
        let another = again.flatMap(record).map { old in
            if let a = old.subject, let b = r.subject { return a != b }
            return old.name != nil && r.name != nil && old.name != r.name
        } ?? false
        let name = same ?? (another ? nil : again) ?? AccountKey.next(for: provider, taken: taken)
        guard write(r, name), PhoneKeys.save(r.token, for: name) else {
            throw PhoneProviderError(message: "The Keychain didn't take the sign-in. Try again.")
        }
        return name
    }

    /// A key pasted in an account's place: it's no longer that sign-in.
    static func replaced(byKeyIn name: String) { forget(name) }

    /// The sign-in is over: its tokens go, the account stays to sign in to again.
    static func end(_ name: String) {
        if var r = record(name) {
            r.token = ""
            r.refresh = nil
            r.profile = nil
            r.expires = nil
            r.ended = true
            write(r, name)
        }
        PhoneKeys.remove(name)
    }

    static func endedWords(_ provider: String) -> PhoneProviderError {
        let name = PhoneCatalog.provider(provider)?.name ?? "This service"
        return PhoneProviderError(message: "Your \(name) sign-in has ended. Sign in again in Settings › \(ThisDevice.name) › \(name).")
    }
}

/// The tokens of the sign-ins that renew, each renewed once at a time: a renewal token is good
/// once, so two at once could end the sign-in.
actor SignInTokens {
    static let shared = SignInTokens()
    private var under: [String: Task<String, Error>] = [:]

    /// The token to send for the account `name`, renewed first when it's about to run out; nil
    /// when there's none. `refused`: the one the service just said no to.
    func token(_ name: String, refused: String? = nil, session: URLSession = .accounts) async throws -> String? {
        if let task = under[name] { return try await task.value }
        let provider = AccountKey.base(name)
        guard let r = SignIns.record(name) else {
            // A pasted key: there's nothing to renew it with.
            return PhoneKeys.key(name).flatMap { $0 == refused ? nil : $0 }
        }
        guard r.ended != true, let service = SignIns.service(provider) else { throw SignIns.endedWords(provider) }
        let left = r.expires?.timeIntervalSinceNow ?? .infinity
        if r.token != refused, left > 120 { return r.token }
        guard r.refresh != nil else {
            if r.token != refused, left > 5 { return r.token }
            SignIns.end(name)
            throw SignIns.endedWords(provider)
        }
        // Its own task: a turn that's stopped doesn't stop a renewal half way.
        let task = Task { () throws -> String in
            let done = await BackgroundWork.begin("\(service.name) sign-in")
            defer { done() }
            let good = r.token != refused && left > 5
            do {
                let new = try await service.renew(r, session: session)
                // Signed out meanwhile: nothing comes back, and what came too late is ended too.
                guard SignIns.record(name) == r else {
                    if SignIns.record(name) == nil { _ = await service.revoke(new, session: session) }
                    throw SignIns.endedWords(provider)
                }
                guard SignIns.write(new, name), PhoneKeys.renew(new.token, for: name) else {
                    throw PhoneProviderError(message: "The Keychain didn't take the renewed \(service.name) sign-in. Try again.")
                }
                return new.token
            } catch SignInFailure.lost where good {
                // The renewal token may be spent: this one is used while it lasts.
                var kept = r
                kept.refresh = nil
                if SignIns.record(name) == r { SignIns.write(kept, name) }
                return r.token
            } catch is SignInFailure {
                if SignIns.record(name) == r { SignIns.end(name) }
                throw SignIns.endedWords(provider)
            } catch {
                guard good else { throw error }
                return r.token
            }
        }
        under[name] = task
        defer { under[name] = nil }
        return try await task.value
    }

    /// Waits for a renewal under way, so what's ended next is the sign-in as it is after it.
    func settled(_ name: String) async { _ = try? await under[name]?.value }

    /// The token Kilo reads an account with, as fresh as the one it runs on.
    func profile(_ name: String, session: URLSession = .accounts) async throws -> String? {
        _ = try await token(name, session: session)
        return SignIns.record(name)?.profile
    }
}

/// A debug build can be pointed at a stand-in for every service at once (`-TrekProviderServer
/// https://localhost:8444`, ios/scripts/providers-standin.py): each address there is the
/// service's id, then the real one's path.
nonisolated enum StandIn {
    static let base: String? = {
        #if DEBUG
        return UserDefaults.standard.string(forKey: "TrekProviderServer")
        #else
        return nil
        #endif
    }()

    static func url(_ provider: String, _ real: String, base: String? = StandIn.base) -> String {
        guard let base, let u = URLComponents(string: real), let host = u.percentEncodedHost, let at = real.range(of: host) else { return real }
        return "\(base)/\(provider)\(real[at.upperBound...])"
    }
}

/// A request to a service's sign-in endpoint: what it answered and with which status.
nonisolated private func post(_ req: URLRequest, _ name: String, session: URLSession) async throws -> (o: [String: Any], http: HTTPURLResponse) {
    let (data, response) = try await session.data(for: req, delegate: StayPut())
    let o = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] ?? [:]
    guard let http = response as? HTTPURLResponse else { throw URLError(.badServerResponse) }
    return (o, http)
}

// MARK: Kilo

/// Kilo's gateway (kilo.ai/docs/gateway/oauth, read 21 December 2026): "no client secret and no
/// app review step". Trek's client is the metadata document on its site. A token lasts ten
/// minutes; the renewal token changes at each use, and using one twice ends the sign-in.
nonisolated struct KiloSignIn: SignInService {
    let id = "kilo"
    let name = "Kilo"
    static let issuer = "https://uts.kiloapps.io"
    static let gateway = "https://ai-gateway.kilo.ai"
    static let run = "kilo-gateway:inference"
    static let read = "kilo-gateway:profile.read"
    /// Waits out the short pause Kilo asks for between two renewals (tests don't).
    var pause: @Sendable (Double) async throws -> Void = { try await Task.sleep(for: .seconds($0)) }

    private func at(_ url: String) -> URL { URL(string: StandIn.url(id, url))! }

    func page(_ a: SignInAttempt) -> URL {
        var c = URLComponents(url: at("\(Self.issuer)/authorize"), resolvingAgainstBaseURL: false)!
        c.queryItems = [
            URLQueryItem(name: "response_type", value: "code"),
            URLQueryItem(name: "client_id", value: HuggingFace.clientID),
            URLQueryItem(name: "redirect_uri", value: a.redirect),
            URLQueryItem(name: "scope", value: "\(Self.run) \(Self.read)"),
            URLQueryItem(name: "resource", value: Self.gateway),
            URLQueryItem(name: "state", value: a.state),
            URLQueryItem(name: "code_challenge", value: OpenRouterSignIn.challenge(a.verifier)),
            URLQueryItem(name: "code_challenge_method", value: "S256"),
        ]
        return c.url!
    }

    func checks(_ callback: OAuthCallback) -> Bool { callback["error"] != nil || callback["iss"] == Self.issuer }

    func finish(_ a: SignInAttempt, code: String, session: URLSession) async throws -> SignInRecord {
        let req = OAuthForm.request(at("\(Self.issuer)/token"), [
            ("grant_type", "authorization_code"), ("client_id", HuggingFace.clientID), ("code", code),
            ("redirect_uri", a.redirect), ("code_verifier", a.verifier)])
        let answer: (o: [String: Any], http: HTTPURLResponse)
        do { answer = try await post(req, name, session: session) } catch let e as URLError {
            // Never asked again with the same code: that would end the sign-in it may have made.
            throw PhoneProviderError(message: "Kilo couldn't be reached: \(e.localizedDescription)")
        }
        guard answer.http.statusCode == 200, var r = Self.record(answer.o) else {
            throw (400 ..< 500).contains(answer.http.statusCode) ? refused : unanswered(answer.http.statusCode)
        }
        if let profile = r.profile, let who = try? await Self.account(profile, session: session, at: at("\(Self.gateway)/api/v1/profile")) {
            r.name = who.name
            r.subject = who.id
        }
        return r
    }

    /// The tokens in an answer: one for each scope, told apart by it.
    static func record(_ o: [String: Any], now: Date = Date()) -> SignInRecord? {
        let issued = o["issued_tokens"] as? [[String: Any]] ?? [o]
        func token(_ scope: String) -> [String: Any]? { issued.first { $0["scope"] as? String == scope } }
        guard let run = token(run), let access = run["access_token"] as? String, !access.isEmpty else { return nil }
        return SignInRecord(name: nil, token: access, refresh: o["refresh_token"] as? String,
                            expires: now.addingTimeInterval((run["expires_in"] as? NSNumber)?.doubleValue ?? 600),
                            profile: token(read)?["access_token"] as? String)
    }

    /// Whose account it is, and the organization it bills where one was chosen.
    static func account(_ token: String, session: URLSession, at url: URL) async throws -> (name: String?, id: String?) {
        var req = URLRequest(url: url, timeoutInterval: 20)
        req.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        let data = try await session.data(for: req, delegate: StayPut()).0
        let o = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
        let a = o?["account"] as? [String: Any], org = o?["organization"] as? [String: Any]
        let who = (a?["email"] as? String) ?? (a?["name"] as? String)
        let ids = [a?["id"] as? String, org?["id"] as? String].compactMap { $0 }
        return ([who, org?["name"] as? String].compactMap { $0 }.joined(separator: " · ").nonEmpty, ids.joined(separator: "/").nonEmpty)
    }

    func renew(_ r: SignInRecord, session: URLSession) async throws -> SignInRecord {
        guard let refresh = r.refresh else { throw SignInFailure.ended }
        for attempt in 0... {
            let req = OAuthForm.request(at("\(Self.issuer)/token"), [
                ("grant_type", "refresh_token"), ("client_id", HuggingFace.clientID), ("refresh_token", refresh)])
            let answer: (o: [String: Any], http: HTTPURLResponse)
            do { answer = try await post(req, name, session: session) } catch let e as URLError {
                // It never left this device: nothing was spent, and it can be asked again.
                if Self.neverSent.contains(e.code) { throw PhoneProviderError(message: "Kilo couldn't be reached: \(e.localizedDescription)") }
                throw SignInFailure.lost
            }
            switch answer.http.statusCode {
            case 200:
                guard var new = Self.record(answer.o) else { throw SignInFailure.lost }
                new.refresh = new.refresh ?? refresh
                new.name = r.name
                new.subject = r.subject
                new.profile = new.profile ?? r.profile
                return new
            case 429 where attempt == 0:
                // Too soon after the last: the renewal token is still good, says Kilo.
                try await pause(min(answer.http.value(forHTTPHeaderField: "Retry-After").flatMap(Double.init) ?? 30, 60))
            case 429: throw PhoneProviderError(message: "Kilo couldn't renew your sign-in just now. Try again in a minute.")
            case 408, 500...: throw SignInFailure.lost
            case 400, 401, 403: throw SignInFailure.ended
            default: throw unanswered(answer.http.statusCode)
            }
        }
        throw SignInFailure.ended
    }

    static let neverSent: Set<URLError.Code> = [.notConnectedToInternet, .cannotFindHost, .cannotConnectToHost, .dnsLookupFailed,
                                                .dataNotAllowed, .internationalRoamingOff, .callIsActive, .secureConnectionFailed]

    func revoke(_ r: SignInRecord, session: URLSession) async -> Bool {
        guard let refresh = r.refresh else { return false }
        let req = OAuthForm.request(at("\(Self.issuer)/revoke"), [
            ("token", refresh), ("token_type_hint", "refresh_token"), ("client_id", HuggingFace.clientID)])
        return (try? await post(req, name, session: session))?.http.statusCode == 200
    }
}

// MARK: NanoGPT

/// NanoGPT's sign-in for local apps (docs.nano-gpt.com, "OAuth PKCE", read 21 December 2026): the
/// user approves on its page, with a spending cap if they like, and Trek gets a key of its own.
nonisolated struct NanoGPTSignIn: SignInService {
    let id = "nanogpt"
    let name = "NanoGPT"
    static let site = "https://nano-gpt.com"

    private func at(_ url: String) -> URL { URL(string: StandIn.url(id, url))! }

    func page(_ a: SignInAttempt) -> URL {
        var c = URLComponents(url: at("\(Self.site)/auth"), resolvingAgainstBaseURL: false)!
        c.queryItems = [
            URLQueryItem(name: "callback_url", value: a.redirect),
            URLQueryItem(name: "code_challenge", value: OpenRouterSignIn.challenge(a.verifier)),
            URLQueryItem(name: "code_challenge_method", value: "S256"),
            URLQueryItem(name: "scope", value: "api.use models.read balance.read"),
            URLQueryItem(name: "state", value: a.state),
            URLQueryItem(name: "client_name", value: "Trek"),
        ]
        return c.url!
    }

    func finish(_ a: SignInAttempt, code: String, session: URLSession) async throws -> SignInRecord {
        var req = URLRequest(url: at("\(Self.site)/api/v1/auth/keys"), timeoutInterval: 30)
        req.httpMethod = "POST"
        req.setValue("application/json", forHTTPHeaderField: "Content-Type")
        req.httpBody = try JSONSerialization.data(withJSONObject: ["grant_type": "authorization_code", "code": code, "code_verifier": a.verifier])
        let answer: (o: [String: Any], http: HTTPURLResponse)
        do { answer = try await post(req, name, session: session) } catch let e as URLError {
            throw PhoneProviderError(message: "NanoGPT couldn't be reached: \(e.localizedDescription)")
        }
        guard answer.http.statusCode == 200, let key = answer.o["key"] as? String, !key.isEmpty else {
            throw (400 ..< 500).contains(answer.http.statusCode) ? refused : unanswered(answer.http.statusCode)
        }
        return SignInRecord(name: nil, token: key, client: answer.o["client_id"] as? String)
    }

    func revoke(_ r: SignInRecord, session: URLSession) async -> Bool {
        var fields = [("token", r.token), ("token_type_hint", "access_token")]
        if let client = r.client { fields.append(("client_id", client)) }
        return (try? await post(OAuthForm.request(at("\(Self.site)/oauth/revoke"), fields), name, session: session))?.http.statusCode == 200
    }
}

nonisolated extension String {
    /// Itself, or nil when it's empty.
    var nonEmpty: String? { isEmpty ? nil : self }
}
