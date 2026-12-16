import Foundation
import WebKit

/// The ways out of a page that its policy (`LivePage.csp`) doesn't close: WebKit carries
/// `webrtc 'block'` but doesn't act on it, so a peer connection reaches any server it's given,
/// and `<link rel="preconnect">` opens a connection to any host named, the policy unasked. The
/// Mac turns both off in the engine; those switches aren't public on iOS, so here:
///
/// - the page runs in an HTML sandbox without `allow-same-origin` (`response`): every frame it
///   makes has an origin of its own, at once and for good, so none hands it a clean window;
/// - in the page and in each frame the constructors are gone before any of its scripts (`own`);
/// - a content rule list stops every request to a host the page may not load from (`rules`),
///   preconnects and name lookups (`dns-prefetch`) with them. Workers have no peer connection, and no window opens.
nonisolated enum LivePageWall {
    /// The page's address. Nothing is fetched from it: Trek hands WebKit the page with it
    /// (`loadSimulatedRequest`), and `.invalid` leads nowhere. It's http so the page is no secure
    /// context, as at `about:blank` before: it's offered no camera, microphone or sign-in.
    static let address = URL(string: "http://page.invalid/")!

    /// What the page comes with. `allow-popups` only lets a tapped `target=_blank` link reach
    /// `createWebViewWith`, which opens no window and hands a web address to Safari.
    static var response: HTTPURLResponse {
        HTTPURLResponse(url: address, statusCode: 200, httpVersion: "HTTP/1.1", headerFields: [
            "Content-Type": "text/html; charset=utf-8",
            "Content-Security-Policy": "sandbox allow-scripts allow-forms allow-modals allow-pointer-lock allow-popups allow-popups-to-escape-sandbox",
            "Referrer-Policy": "no-referrer",
            "X-DNS-Prefetch-Control": "off",
        ])!
    }

    /// Run before the page's scripts in its own world, in every frame: the Mac's list of
    /// constructors (`artifact::bootstrap_with`), gone for good. `document.cookie` reads as empty,
    /// where a sandboxed page would throw.
    static let own = """
    (() => {
      for (const name of ['RTCPeerConnection', 'webkitRTCPeerConnection', 'RTCDataChannel', 'RTCIceTransport', 'RTCSctpTransport', 'RTCDtlsTransport']) {
        try { Object.defineProperty(window, name, { value: undefined, configurable: false, writable: false }); } catch (_) {}
      }
      try { Object.defineProperty(document, 'cookie', { get: () => '', set: () => {} }); } catch (_) {}
    })();
    """

    /// The sites a page may load from at all: those in its policy. Which of their files is the
    /// policy's to say.
    static func open(_ hosts: [String]) -> [String] {
        var out: [String] = []
        for part in LivePageNet.csp(hosts).split(whereSeparator: { $0 == " " || $0 == ";" }) where part.hasPrefix("https://") {
            let host = String(part.dropFirst(8).prefix { $0 != "/" })
            if !host.isEmpty, !out.contains(host) { out.append(host) }
        }
        return out
    }

    /// The content rules for a page the user allowed `hosts`: nothing over the network but to the
    /// open sites.
    static func rules(_ hosts: [String]) -> String {
        func rule(_ filter: String, _ action: String) -> String {
            "{\"trigger\":{\"url-filter\":\"\(filter)\"},\"action\":{\"type\":\"\(action)\"}}"
        }
        let blocked = ["^https?://", "^wss?://"].map { rule($0, "block") }
        let open = open(hosts).flatMap { host in
            let host = host.replacingOccurrences(of: ".", with: "\\\\.")
            return ["^https://\(host)/", "^wss://\(host)/"].map { rule($0, "ignore-previous-rules") }
        }
        return "[" + (blocked + open).joined(separator: ",") + "]"
    }

    /// The rules compiled, once for each set of sites while the app runs. `nil` if WebKit won't:
    /// the page still runs, held by its policy and the sandbox.
    @MainActor static func list(_ hosts: [String]) async -> WKContentRuleList? {
        let rules = rules(hosts)
        if let hit = compiled[rules] { return hit }
        if store == nil {
            let dir = FileManager.default.temporaryDirectory.appending(path: "page-rules-\(UUID().uuidString)")
            try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
            store = WKContentRuleListStore(url: dir)
        }
        made += 1
        let list = try? await store?.compileContentRuleList(forIdentifier: "page-\(made)", encodedContentRuleList: rules)
        if let list { compiled[rules] = list }
        return list
    }

    @MainActor private static var store: WKContentRuleListStore?
    @MainActor private static var compiled: [String: WKContentRuleList] = [:]
    @MainActor private static var made = 0
}
