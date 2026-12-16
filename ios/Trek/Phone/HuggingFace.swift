import AuthenticationServices
import Foundation

/// The user's Hugging Face account on this device: signed in with the browser, or with a token
/// they pasted. It runs models at Hugging Face's Inference Providers (a provider like the others,
/// `PhoneCatalog`), and downloads models whose owners ask who's downloading.
///
/// The token is kept where every provider's key is (`PhoneKeys`, under `huggingface`); a sign-in
/// also has the record here, which says whose it is and renews it.
nonisolated enum HuggingFace {
    static let id = "huggingface"
    /// Trek's client at Hugging Face is this file on Trek's site (a Client ID Metadata Document):
    /// no registration and no secret, as suits an app whose source is public.
    static let clientID = "https://trekdesktop.com/.well-known/oauth-cimd"
    static let callbackPath = "/callback"
    /// Who you are; Inference Providers; public models whose owners gave you access.
    static let scopes = ["openid", "profile", "inference-api", "gated-repos"]
    static let site = URL(string: "https://huggingface.co")!
    /// Where a token is made, with the one permission it needs ticked.
    static let tokensPage = "https://huggingface.co/settings/tokens/new?ownUserPermissions=inference.serverless.write&tokenType=fineGrained"
    static let usage = URL(string: "https://huggingface.co/settings/inference-providers/overview")!

    struct Account: Codable, Equatable, Sendable {
        var name: String
        /// The token this says whose it is: another in its place (pasted) is another account's.
        var token: String
        var refresh: String?
        var expires: Date?
    }

    static let box = KeychainBox(service: "dev.trek.TrekMobile.huggingface")

    /// The signed-in account; nil when there's none, or a pasted token is in use.
    static var account: Account? {
        guard let key = PhoneKeys.key(id), let a: Account = box.read("account"), a.token == key else { return nil }
        return a
    }

    static func signOut() -> Bool {
        guard PhoneKeys.remove(id) else { return false }
        box.remove("account")
        PhoneModelLists.forget(id)
        return true
    }

    // MARK: Signing in

    struct Attempt: Sendable {
        var verifier: String
        var state: String
        var redirect = ""

        init() throws {
            verifier = try OpenRouterSignIn.random(48)
            state = try OpenRouterSignIn.random(24)
        }

        func url() -> URL {
            var c = URLComponents(url: HuggingFace.site.appending(path: "oauth/authorize"), resolvingAgainstBaseURL: false)!
            c.queryItems = [
                URLQueryItem(name: "client_id", value: HuggingFace.clientID),
                URLQueryItem(name: "redirect_uri", value: redirect),
                URLQueryItem(name: "response_type", value: "code"),
                URLQueryItem(name: "scope", value: HuggingFace.scopes.joined(separator: " ")),
                URLQueryItem(name: "state", value: state),
                URLQueryItem(name: "code_challenge", value: OpenRouterSignIn.challenge(verifier)),
                URLQueryItem(name: "code_challenge_method", value: "S256"),
            ]
            return c.url!
        }

        func code(_ callback: URL) throws -> String {
            let values = OAuthCallback(callback)
            guard values["state"] == state else { throw PhoneProviderError(message: "That answer was for another sign-in. Try again.") }
            if let error = values["error"] {
                throw PhoneProviderError(message: error == "access_denied" ? "Hugging Face wasn't connected: the request was declined."
                                         : "Hugging Face didn't finish the sign-in. \(values["error_description"] ?? "Try again.")")
            }
            guard let code = values["code"] else { throw PhoneProviderError(message: "Hugging Face didn't finish the sign-in. Try again.") }
            return code
        }
    }

    /// Trades the code for a token, asks whose it is, and keeps both.
    static func finish(_ attempt: Attempt, callback: URL, session: URLSession = .shared) async throws {
        let t = try await token([("grant_type", "authorization_code"), ("client_id", clientID), ("code", attempt.code(callback)),
                                 ("redirect_uri", attempt.redirect), ("code_verifier", attempt.verifier)], session: session)
        var req = URLRequest(url: site.appending(path: "oauth/userinfo"), timeoutInterval: 30)
        req.setValue("Bearer \(t.token)", forHTTPHeaderField: "Authorization")
        let who = try? await session.data(for: req, delegate: StayPut()).0
        let o = who.flatMap { (try? JSONSerialization.jsonObject(with: $0)) as? [String: Any] }
        let name = (o?["preferred_username"] as? String) ?? (o?["name"] as? String) ?? "Hugging Face"
        guard box.write(Account(name: name, token: t.token, refresh: t.refresh, expires: t.expires), "account"),
              PhoneKeys.save(t.token, for: id) else { throw PhoneProviderError(message: "The Keychain didn't take the sign-in. Try again.") }
    }

    /// The token to send, renewed first when it's about to run out; nil when there's none.
    static func token(session: URLSession = .shared) async throws -> String? {
        guard let key = PhoneKeys.key(id) else { return nil }
        guard let a = account, let expires = a.expires, expires.timeIntervalSinceNow < 120 else { return key }
        guard let refresh = a.refresh else {
            if expires > Date() { return key }
            throw ended
        }
        return try await HuggingFaceRenewal.shared.renew(a, refresh, session: session)
    }

    static var ended: PhoneProviderError {
        PhoneProviderError(message: "Your Hugging Face sign-in has ended. Sign in again in Settings › \(ThisDevice.name) › Hugging Face.")
    }

    struct Granted { var token: String; var refresh: String?; var expires: Date? }

    static func token(_ fields: [(String, String)], session: URLSession) async throws -> Granted {
        let data: Data, response: URLResponse
        do { (data, response) = try await session.data(for: OAuthForm.request(site.appending(path: "oauth/token"), fields), delegate: StayPut()) } catch let e as URLError {
            throw PhoneProviderError(message: "Hugging Face couldn't be reached: \(e.localizedDescription)")
        }
        let status = (response as? HTTPURLResponse)?.statusCode ?? 0
        let o = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
        guard status == 200, let token = o?["access_token"] as? String, !token.isEmpty else {
            if (400..<500).contains(status) { throw Refused() }
            throw PhoneProviderError(message: "Hugging Face didn't answer the sign-in (\(status)). Try again in a moment.")
        }
        return Granted(token: token, refresh: o?["refresh_token"] as? String,
                       expires: (o?["expires_in"] as? NSNumber).map { Date().addingTimeInterval($0.doubleValue) })
    }

    struct Refused: LocalizedError { var errorDescription: String? { "Hugging Face didn't accept the sign-in. Try again." } }
}

/// One renewal at a time.
actor HuggingFaceRenewal {
    static let shared = HuggingFaceRenewal()
    private var under: Task<String, Error>?

    func renew(_ a: HuggingFace.Account, _ refresh: String, session: URLSession) async throws -> String {
        if let under { return try await under.value }
        let task = Task { () throws -> String in
            let done = await BackgroundWork.begin("Hugging Face sign-in")
            defer { done() }
            do {
                let t = try await HuggingFace.token([("grant_type", "refresh_token"), ("client_id", HuggingFace.clientID), ("refresh_token", refresh)], session: session)
                // Signed out meanwhile: nothing comes back.
                guard HuggingFace.account == a else { throw HuggingFace.ended }
                HuggingFace.box.write(HuggingFace.Account(name: a.name, token: t.token, refresh: t.refresh ?? refresh, expires: t.expires), "account")
                PhoneKeys.save(t.token, for: HuggingFace.id)
                return t.token
            } catch is HuggingFace.Refused {
                throw HuggingFace.ended
            }
        }
        under = task
        defer { under = nil }
        return try await task.value
    }
}
