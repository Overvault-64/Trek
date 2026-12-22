import AuthenticationServices
import SwiftUI

/// The accounts on this phone as the screens show them, and what the user does with them: add,
/// name, use for new threads, sign in again, remove. ChatGPT's are in `ChatGPTAccounts`; which
/// accounts are at their limit is here for all of them.
@MainActor @Observable
final class PhoneAccountBook {
    static let shared = PhoneAccountBook()

    private(set) var all: [PhoneAccount] = []
    /// By account name: what its service says of its use, and how its last check went.
    private(set) var usage: [String: AccountUsage] = [:]
    private(set) var checks: [String: PhoneKeyCheck] = [:]
    private(set) var checking: Set<String> = []
    /// The service being signed in to.
    private(set) var signingIn: String?
    /// What went wrong last at a service, by its id.
    var notes: [String: String] = [:]
    /// Those of `notes` that say what else can be done, not that something went wrong.
    private(set) var advice: [String: String] = [:]
    /// Moved when an account reaches a limit, or is let go.
    private var limits = 0

    private let session: URLSession

    init(session: URLSession = .accounts) {
        self.session = session
        reload()
        for name in [PhoneKeys.changed, PhoneLimits.changed] {
            NotificationCenter.default.addObserver(forName: name, object: nil, queue: .main) { [weak self] _ in
                MainActor.assumeIsolated {
                    self?.limits += 1
                    self?.reload()
                }
            }
        }
    }

    /// The agents at their limit now, by key.
    var out: Set<String> {
        _ = limits
        return PhoneLimits.out()
    }

    func reload() {
        let now = PhoneAccount.all()
        if now != all { all = now }
    }

    func of(_ provider: String) -> [PhoneAccount] { all.filter { $0.provider == provider } }
    func title(_ a: PhoneAccount) -> String { a.title(among: of(a.provider)) }

    /// Whether a thread could run on one of the accounts at `p` now.
    func ready(_ p: PhoneProviderInfo) -> Bool {
        of(p.id).contains { !$0.ended && !refused($0) && !out.contains($0.agentKey) && !PhoneModelLists.models(for: p, account: $0.name).isEmpty }
    }

    /// Its service said no to it when it was last asked.
    func refused(_ a: PhoneAccount) -> Bool {
        if case .refused = checks[a.name] { true } else { false }
    }

    // MARK: Adding

    /// Signs in to `p` in its own page, on the account `name` again or (nil) on one more. For one
    /// more the page opens with nobody signed in, so it isn't the first one again. Answers with
    /// the account signed in to; nil when none was.
    @discardableResult
    func signIn(_ p: PhoneProviderInfo, again name: String? = nil, label: String = "", web: WebAuthenticationSession) async -> String? {
        guard signingIn == nil else { return nil }
        signingIn = p.id
        notes[p.id] = nil
        defer { signingIn = nil }
        let fresh = name == nil && !of(p.id).isEmpty
        do {
            let done: String
            if let service = SignIns.service(p.id) {
                var attempt = try SignInAttempt(service)
                let callback = try await LoopbackSignIn.run(web: web, fresh: fresh, path: SignInAttempt.callbackPath, state: attempt.state) { port in
                    attempt.redirect = SignInAttempt.redirect(port: port)
                    return attempt.url()
                }
                done = try await SignIns.finish(attempt, callback: callback, again: name, session: session)
            } else {
                done = try await openRouter(again: name, fresh: fresh, web: web)
            }
            // Its models and usage are read on the page it's shown on.
            Task { await added(done, label: label) }
            return done
        } catch is CancellationError {
            // Closed by the user: nothing to say.
        } catch let e as ASWebAuthenticationSessionError where e.code == .canceledLogin {
        } catch {
            notes[p.id] = error.localizedDescription
        }
        return nil
    }

    /// OpenRouter's page hands over a key of the user's own, through Trek's site.
    private func openRouter(again name: String?, fresh: Bool, web: WebAuthenticationSession) async throws -> String {
        let request = try OpenRouterSignIn.begin()
        let callback = try await web.authenticate(using: request.url, callbackURLScheme: OpenRouterSignIn.callbackScheme,
                                                  preferredBrowserSession: fresh ? .ephemeral : nil)
        let code = try OpenRouterSignIn.code(from: callback, state: request.state).get()
        let key = try await OpenRouterSignIn.key(code: code, verifier: request.verifier, session: session)
        let name = name ?? AccountKey.next(for: "openrouter", taken: Set(of("openrouter").map(\.name)))
        guard PhoneKeys.save(key, for: name) else { throw PhoneProviderError(message: "The Keychain didn't take the key. Try again.") }
        return name
    }

    /// Keeps a pasted key: on the account `name`, on the one that already has that very key, or as
    /// one more. Answers with the account's name; nil when the Keychain didn't take it.
    func save(_ key: String, for p: PhoneProviderInfo, in name: String? = nil, label: String = "", synced: Bool) -> String? {
        let key = key.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !key.isEmpty else { return nil }
        let mine = of(p.id).map(\.name)
        let place = name ?? mine.first { PhoneKeys.key($0) == key } ?? AccountKey.next(for: p.id, taken: Set(mine))
        guard PhoneKeys.save(key, for: place, synced: synced) else { return nil }
        SignIns.replaced(byKeyIn: place)
        notes[p.id] = nil
        Task { await added(place, label: label) }
        return place
    }

    private func added(_ name: String, label: String) async {
        if !label.trimmingCharacters(in: .whitespaces).isEmpty { AccountLabels.set(label, for: name) }
        PhoneLimits.clear("direct:\(name)")
        reload()
        await check(name)
        await readUsage(name)
    }

    // MARK: Looking

    /// Reads the account's models with its key: that it works, and what it offers.
    func check(_ name: String) async {
        guard let p = PhoneCatalog.provider(AccountKey.base(name)), checking.insert(name).inserted else { return }
        defer { checking.remove(name) }
        checks[name] = nil
        let key: String
        do {
            guard let now = try await SignInTokens.shared.token(name, session: session) else { return }
            key = now
        } catch {
            reload()
            if !all.contains(where: { $0.name == name && $0.ended }) { checks[name] = .unchecked(error.localizedDescription) }
            return
        }
        // The answer counts only while this is still the saved key: one about a key removed or
        // replaced meanwhile is dropped, its list with it.
        let current: @Sendable () -> Bool = { PhoneKeys.key(name) == key }
        let result = await PhoneKeyCheck.run(p, key: key, for: name, session: session, keep: current)
        guard current() else { return }
        checks[name] = result
        // A new model list: the model menu changes.
        NotificationCenter.default.post(name: PhoneKeys.changed, object: name)
    }

    /// Asks the service how much is used, where it says.
    func readUsage(_ name: String) async {
        guard let now = await PhoneUsage.read(name, session: session) else { return }
        usage[name] = now
        let agent = "direct:\(name)"
        if now.out {
            PhoneLimits.mark(agent, until: now.resets)
        } else if AccountKey.base(name) != "openrouter" {
            // (OpenRouter tells of the key's own limit, not of the account's credits.)
            PhoneLimits.clear(agent)
        }
    }

    // MARK: Changing

    func rename(_ name: String, _ label: String) {
        AccountLabels.set(label, for: name)
        announce(name)
    }

    /// New threads on this service start on this account. Those that are there stay on theirs.
    func setDefault(_ a: PhoneAccount) {
        AccountDefaults.set(a.name, for: a.provider)
        announce(a.name)
    }

    /// Off this phone: its key or tokens, its name, its models. A sign-in is ended at the service
    /// too, after it's gone from here.
    func remove(_ a: PhoneAccount) async {
        await SignInTokens.shared.settled(a.name)
        let record = SignIns.record(a.name)
        guard SignIns.forget(a.name), PhoneKeys.remove(a.name) else {
            notes[a.provider] = "The Keychain kept \(title(a)). Try again."
            return
        }
        PhoneModelLists.forget(a.name)
        AccountLabels.set(nil, for: a.name)
        PhoneLimits.clear(a.agentKey)
        PhoneTally.forget(a.agentKey)
        if AccountDefaults.name(a.provider) == a.name { AccountDefaults.set(nil, for: a.provider) }
        usage[a.name] = nil
        checks[a.name] = nil
        notes[a.provider] = nil
        announce(a.name)
        guard let record, record.ended != true, let service = SignIns.service(a.provider) else { return }
        let done = BackgroundWork.begin("\(service.name) sign-out")
        defer { done() }
        if await !service.revoke(record, session: session) {
            let words = "Signed out on this \(ThisDevice.noun). To end it at \(service.name) too, remove Trek in your account there."
            notes[a.provider] = words
            advice[a.provider] = words
        }
    }

    private func announce(_ name: String) {
        reload()
        NotificationCenter.default.post(name: PhoneKeys.changed, object: name)
    }
}
