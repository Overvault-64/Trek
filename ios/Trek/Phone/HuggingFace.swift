import Foundation

/// The user's Hugging Face accounts on this device: signed in with the browser, or with a token
/// they pasted. One runs models at Hugging Face's Inference Providers (a provider like the others,
/// `PhoneCatalog`), and downloads models whose owners ask who's downloading.
nonisolated enum HuggingFace {
    static let id = "huggingface"
    /// Trek's client is this file on Trek's site (a Client ID Metadata Document): no registration
    /// and no secret, as suits an app whose source is public. Kilo takes it too.
    static let clientID = "https://trekdesktop.com/.well-known/oauth-cimd"
    /// Who you are; Inference Providers; public models whose owners gave you access.
    static let scopes = ["openid", "profile", "inference-api", "gated-repos"]
    static let site = URL(string: "https://huggingface.co")!
    /// Where a token is made, with the one permission it needs ticked.
    static let tokensPage = "https://huggingface.co/settings/tokens/new?ownUserPermissions=inference.serverless.write&tokenType=fineGrained"
    static let usage = URL(string: "https://huggingface.co/settings/inference-providers/overview")!
    static let service = HuggingFaceSignIn()

    /// Where the first account's sign-in is kept.
    static let box = KeychainBox(service: "dev.trek.TrekMobile.huggingface")

    /// The token to download with: the account new threads use.
    static func token(session: URLSession = .accounts) async throws -> String? {
        guard let a = PhoneAccount.of(id).first(where: { !$0.ended }) else { return nil }
        return try await SignInTokens.shared.token(a.name, session: session)
    }
}

nonisolated struct HuggingFaceSignIn: SignInService {
    let id = HuggingFace.id
    let name = "Hugging Face"
    /// Tests give their own.
    var site = HuggingFace.site

    private func at(_ path: String) -> URL { URL(string: StandIn.url(id, site.appending(path: path).absoluteString))! }

    func page(_ a: SignInAttempt) -> URL {
        var c = URLComponents(url: at("oauth/authorize"), resolvingAgainstBaseURL: false)!
        c.queryItems = [
            URLQueryItem(name: "client_id", value: HuggingFace.clientID),
            URLQueryItem(name: "redirect_uri", value: a.redirect),
            URLQueryItem(name: "response_type", value: "code"),
            URLQueryItem(name: "scope", value: HuggingFace.scopes.joined(separator: " ")),
            URLQueryItem(name: "state", value: a.state),
            URLQueryItem(name: "code_challenge", value: OpenRouterSignIn.challenge(a.verifier)),
            URLQueryItem(name: "code_challenge_method", value: "S256"),
        ]
        return c.url!
    }

    func finish(_ a: SignInAttempt, code: String, session: URLSession) async throws -> SignInRecord {
        var r: SignInRecord
        do {
            r = try await granted([("grant_type", "authorization_code"), ("client_id", HuggingFace.clientID), ("code", code),
                                   ("redirect_uri", a.redirect), ("code_verifier", a.verifier)], session: session)
        } catch is SignInFailure { throw refused }
        var req = URLRequest(url: at("oauth/userinfo"), timeoutInterval: 30)
        req.setValue("Bearer \(r.token)", forHTTPHeaderField: "Authorization")
        let who = try? await session.data(for: req, delegate: StayPut()).0
        let o = who.flatMap { (try? JSONSerialization.jsonObject(with: $0)) as? [String: Any] }
        r.name = (o?["preferred_username"] as? String) ?? (o?["name"] as? String)
        r.subject = o?["sub"] as? String
        return r
    }

    func renew(_ r: SignInRecord, session: URLSession) async throws -> SignInRecord {
        guard let refresh = r.refresh else { throw SignInFailure.ended }
        var new = try await granted([("grant_type", "refresh_token"), ("client_id", HuggingFace.clientID), ("refresh_token", refresh)], session: session)
        new.refresh = new.refresh ?? refresh
        new.name = r.name
        new.subject = r.subject
        return new
    }

    private func granted(_ fields: [(String, String)], session: URLSession) async throws -> SignInRecord {
        let data: Data, response: URLResponse
        do { (data, response) = try await session.data(for: OAuthForm.request(at("oauth/token"), fields), delegate: StayPut()) } catch let e as URLError {
            throw PhoneProviderError(message: "Hugging Face couldn't be reached: \(e.localizedDescription)")
        }
        let status = (response as? HTTPURLResponse)?.statusCode ?? 0
        let o = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
        guard status == 200, let token = o?["access_token"] as? String, !token.isEmpty else {
            if [400, 401, 403].contains(status) { throw SignInFailure.ended }
            throw unanswered(status)
        }
        return SignInRecord(name: nil, token: token, refresh: o?["refresh_token"] as? String,
                            expires: (o?["expires_in"] as? NSNumber).map { Date().addingTimeInterval($0.doubleValue) })
    }
}
