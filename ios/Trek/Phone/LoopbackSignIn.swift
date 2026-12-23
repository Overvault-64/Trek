import AuthenticationServices
import SwiftUI

/// A sign-in in the system's browser sheet whose answer comes back to this app at 127.0.0.1
/// (`LoopbackListener`), as ChatGPT's and Hugging Face's do.
enum LoopbackSignIn {
    /// What the listener's answer sends the sheet to, which closes it. Nothing is in it but that.
    static let scheme = "trek-signed-in"
    static let closing = URL(string: "\(scheme)://done")!

    /// Shows a page until it goes to an address of `scheme`, or is closed (which throws).
    typealias Browser = @MainActor (_ page: URL, _ scheme: String) async throws -> Void

    /// The port the page comes back to belongs to something else on this device.
    struct PortTaken: Error {}

    /// The system's own browser sheet.
    /// `fresh`: with nobody signed in to anything in it, to sign in to another account than the
    /// one the browser remembers.
    static func browser(_ web: WebAuthenticationSession, fresh: Bool = false) -> Browser {
        { page, scheme in
            _ = try await web.authenticate(using: page, callbackURLScheme: scheme, preferredBrowserSession: fresh ? .ephemeral : nil)
        }
    }

    static func run(web: WebAuthenticationSession, fresh: Bool = false, path: String, state: String, url: (_ port: UInt16) -> URL) async throws -> URL {
        try await run(in: browser(web, fresh: fresh), path: path, state: state, url: url)
    }

    /// Opens the page `url` makes for the listener's port and waits for the callback at `path`
    /// whose `state` is this attempt's. Throws `CancellationError` when the user closes the sheet,
    /// and `PortTaken` when it has to be `port` and that can't be had.
    static func run(in browser: @escaping Browser, path: String, state: String, port: UInt16? = nil,
                    url: (_ port: UInt16) -> URL) async throws -> URL {
        let listener = LoopbackListener(path: path, then: closing) { callback in
            OAuthCallback(callback)["state"] == state
        }
        defer { listener.stop() }
        let got: UInt16
        do { got = try await listener.start(on: port) } catch { throw port == nil ? error : PortTaken() }
        let page = url(got)
        // Left for a password manager and opened again: iOS took the listener's socket.
        let back = NotificationCenter.default.addObserver(forName: UIApplication.willEnterForegroundNotification, object: nil, queue: .main) { _ in
            listener.revive()
        }
        defer { NotificationCenter.default.removeObserver(back) }

        let answer = Task { try await listener.callback() }
        let sheet = Task { @MainActor in
            try await browser(page, scheme)
        }
        // The answer closes the sheet; if that didn't, this does.
        let closer = Task {
            _ = try? await answer.value
            try? await Task.sleep(for: .seconds(2))
            sheet.cancel()
        }
        defer { closer.cancel() }
        return try await withTaskCancellationHandler {
            do {
                try await sheet.value
            } catch {
                // Closed. A callback that had already come still counts.
                guard let url = await listener.arrived() else {
                    if listener.failed { throw PhoneProviderError(message: "The sign-in was interrupted. Try again.") }
                    if let e = error as? ASWebAuthenticationSessionError, e.code == .canceledLogin { throw CancellationError() }
                    throw error
                }
                return url
            }
            return try await answer.value
        } onCancel: {
            sheet.cancel()
            listener.stop()
        }
    }
}

/// The parameters of an OAuth callback, each name's first value.
nonisolated struct OAuthCallback: Sendable {
    private var values: [String: String] = [:]

    init(_ url: URL) {
        // `+` is a space in a query a web server wrote.
        let query = (url.query(percentEncoded: true) ?? "").replacingOccurrences(of: "+", with: "%20")
        var c = URLComponents()
        c.percentEncodedQuery = query
        for item in c.queryItems ?? [] where values[item.name] == nil { values[item.name] = item.value ?? "" }
    }

    /// Nil when it isn't there or is empty.
    subscript(_ name: String) -> String? { values[name].flatMap { $0.isEmpty ? nil : $0 } }
}

/// A form-encoded body, as OAuth's token endpoints take.
nonisolated enum OAuthForm {
    static func encode(_ fields: [(String, String)]) -> Data {
        let allowed = CharacterSet(charactersIn: "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-._~")
        func e(_ s: String) -> String { s.addingPercentEncoding(withAllowedCharacters: allowed) ?? "" }
        return Data(fields.map { "\(e($0.0))=\(e($0.1))" }.joined(separator: "&").utf8)
    }

    static func request(_ url: URL, _ fields: [(String, String)]) -> URLRequest {
        var req = URLRequest(url: url, timeoutInterval: 30)
        req.httpMethod = "POST"
        req.setValue("application/x-www-form-urlencoded", forHTTPHeaderField: "Content-Type")
        req.setValue("application/json", forHTTPHeaderField: "Accept")
        req.httpBody = encode(fields)
        return req
    }
}
