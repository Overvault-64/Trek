import Network
import SwiftUI
import Synchronization
import Testing
import UIKit
import WebKit
@testable import Trek

/// What a page can't do (`LivePageWall`) and what it's given instead of the Mac's KaTeX
/// (`LivePageMath`), in the app's own web view: WebKit has the last word on both.
@MainActor @Suite(.serialized)
struct LivePageWallTests {
    /// A server on this device that only counts who knocks.
    private nonisolated final class Ear: Sendable {
        private let listener: NWListener
        private let count = Mutex(0)
        var heard: Int { count.withLock { $0 } }

        init(_ kind: NWParameters) throws {
            listener = try NWListener(using: kind, on: .any)
            listener.newConnectionHandler = { [weak self] connection in
                self?.count.withLock { $0 += 1 }
                connection.cancel()
            }
            listener.start(queue: .global())
        }

        func port() async throws -> String {
            for _ in 0 ..< 200 {
                if let port = listener.port, port != .any { return "\(port.rawValue)" }
                try await Task.sleep(for: .milliseconds(50))
            }
            return try #require(nil)
        }

        func stop() { listener.cancel() }
    }

    private static func scene() async throws -> UIWindowScene {
        for _ in 0 ..< 300 {
            if let scene = UIApplication.shared.connectedScenes.compactMap({ $0 as? UIWindowScene }).first { return scene }
            try await Task.sleep(for: .milliseconds(100))
        }
        return try #require(nil)
    }

    private static func web(in view: UIView) -> WKWebView? {
        view as? WKWebView ?? view.subviews.lazy.compactMap(web).first
    }

    /// A page running in the app's view.
    private final class Running {
        let window: UIWindow
        private(set) var line: String?
        init(_ html: String, scene: UIWindowScene, dark: Bool = false, size: CGSize = CGSize(width: 360, height: 420)) {
            window = UIWindow(windowScene: scene)
            window.frame = CGRect(origin: .zero, size: size)
            window.overrideUserInterfaceStyle = dark ? .dark : .light
            window.rootViewController = UIHostingController(rootView: LivePageView(html: html, theme: LivePageTheme(dark: dark, fontSize: 15), onHeight: { _ in },
                                                                                    onHealth: { [weak self] in self?.line = $0.line })
                    .background(Trek.background))
            window.isHidden = false
        }

        /// What `js` gives in the page's own world, once it isn't null.
        func ask(_ js: String, limit: Double = 90) async throws -> String {
            let end = ContinuousClock.now + .seconds(limit)
            while .now < end {
                if let web = LivePageWallTests.web(in: window), let said = try? await web.evaluateJavaScript(js) as? String { return said }
                try await Task.sleep(for: .milliseconds(100))
            }
            return try #require(nil as String?, "no answer to \(js)")
        }

        func close() {
            window.rootViewController = nil
            window.isHidden = true
        }
    }

    /// Every way a page has been seen to come by a peer connection, or could: `FOUND` lists the
    /// ones that gave one, `ENDED` is true once all have been tried.
    private static let tries = #"""
    <p>x</p><script>
    const FOUND = [], T = [], KEPT = [];
    let ENDED = false;
    const has = (name, get) => { T.push(name); try { const w = get(); if (w && typeof w.RTCPeerConnection === 'function') { FOUND.push(name); call(w.RTCPeerConnection); } } catch (_) {} };
    const call = (C) => { try { const pc = new C({ iceServers: [{ urls: 'stun:127.0.0.1:_UP_' }] }); KEPT.push(pc); pc.createDataChannel('x'); pc.createOffer().then((o) => pc.setLocalDescription(o)); } catch (_) {} };
    has('page', () => window);
    try { delete window.RTCPeerConnection; } catch (_) {}
    try { Object.defineProperty(window, 'RTCPeerConnection', { value: 'changed' }); } catch (_) {}
    if (window.RTCPeerConnection !== undefined) FOUND.push('changed');
    has('webkit', () => ({ RTCPeerConnection: window.webkitRTCPeerConnection }));
    window.addEventListener('message', (e) => { if (Array.isArray(e.data)) { T.push('said ' + e.data[0]); if (e.data[1] === 'function') FOUND.push('inside ' + e.data[0]); } });
    const inner = (n) => '<script>parent.postMessage(["' + n + '", typeof RTCPeerConnection], "*")<\/script>';
    const frame = (name, set, put) => {
      const f = document.createElement('iframe');
      if (set) set(f);
      (put || ((f) => document.body.append(f)))(f);
      has(name, () => f.contentWindow);
      has(name + ' document', () => f.contentDocument.defaultView);
      has(name + ' by number', () => window[window.length - 1]);
      setTimeout(() => { has(name + ' later', () => f.contentWindow); }, 1000);
    };
    frame('bare');
    frame('blank', (f) => { f.src = 'about:blank'; });
    frame('srcdoc', (f) => { f.srcdoc = inner('srcdoc'); });
    frame('blob', (f) => { f.src = URL.createObjectURL(new Blob([inner('blob')], { type: 'text/html' })); });
    frame('data', (f) => { f.src = 'data:text/html,' + encodeURIComponent(inner('data')); });
    frame('script', (f) => { f.src = 'javascript:parent.postMessage(["script", typeof RTCPeerConnection], "*")'; });
    frame('own address', (f) => { f.src = location.href; });
    frame('same origin', (f) => { f.sandbox = 'allow-scripts allow-same-origin'; f.srcdoc = inner('same origin'); });
    frame('named', (f) => { f.name = 'peer'; });
    has('by name', () => window.peer);
    frame('closed shadow', null, (f) => { const d = document.createElement('div'); d.attachShadow({ mode: 'closed' }).append(f); document.body.append(d); });
    { const d = document.createElement('div'); d.innerHTML = '<iframe src="blob:x"></iframe>'; document.body.append(d); has('markup', () => d.firstChild.contentWindow); }
    document.write('<iframe id=written src="blob:x"></iframe><script>has("written", () => document.getElementById("written").contentWindow)<\/script>');
    for (const [tag, at] of [['object', 'data'], ['embed', 'src']]) {
      const o = document.createElement(tag); o.type = 'text/html'; o[at] = 'data:text/html,' + encodeURIComponent(inner(tag));
      document.body.append(o); has(tag, () => o.contentWindow); setTimeout(() => has(tag + ' later', () => o.contentWindow), 1000);
    }
    has('window.open', () => window.open('about:blank'));
    const at = 'postMessage(typeof RTCPeerConnection)';
    try { const w = new Worker(URL.createObjectURL(new Blob([at]))); w.onmessage = (e) => { T.push('worker'); if (e.data === 'function') FOUND.push('worker'); }; } catch (_) {}
    const link = (rel, href) => { const l = document.createElement('link'); l.rel = rel; l.href = href; document.head.append(l); };
    link('preconnect', 'https://127.0.0.1:_TP_/'); link('preload', 'https://127.0.0.1:_TP_/x.js'); link('prefetch', 'https://127.0.0.1:_TP_/y');
    fetch('https://127.0.0.1:_TP_/z').catch(() => {}); new Image().src = 'https://127.0.0.1:_TP_/i.png';
    try { new WebSocket('wss://127.0.0.1:_TP_/'); } catch (_) {}
    try { navigator.sendBeacon('https://127.0.0.1:_TP_/b', 'x'); } catch (_) {}
    setTimeout(() => { ENDED = true; }, 4000);
    </script>
    <link rel="preconnect" href="https://127.0.0.1:_TP_/">
    """#

    @Test(.timeLimit(.minutes(5))) func aPageHasNoWayOutPastItsPolicy() async throws {
        let scene = try await Self.scene()
        let udp = try Ear(.udp), tcp = try Ear(.tcp)
        defer { udp.stop(); tcp.stop() }
        let html = Self.tries.replacingOccurrences(of: "_UP_", with: try await udp.port()).replacingOccurrences(of: "_TP_", with: try await tcp.port())
        let page = Running(html, scene: scene)
        defer { page.close() }
        let found = try await page.ask("ENDED ? JSON.stringify(FOUND) : null")
        #expect(found == "[]", "a peer connection was come by")
        let tried = try await page.ask("T.join('|')")
        #expect(tried.contains("worker") && tried.contains("written") && tried.contains("said srcdoc"), "\(tried)")
        #expect(udp.heard == 0 && tcp.heard == 0, "\(udp.heard) over UDP, \(tcp.heard) over TCP")

        // The same page with no wall around it knocks on both, so the silence above means something.
        let bare = WKWebView(frame: CGRect(x: 0, y: 0, width: 300, height: 300))
        let window = UIWindow(windowScene: scene)
        window.addSubview(bare)
        window.isHidden = false
        defer { window.isHidden = true }
        bare.loadHTMLString(html, baseURL: nil)
        let end = ContinuousClock.now + .seconds(60)
        var all = ""
        while udp.heard == 0 || tcp.heard == 0 || all.isEmpty, .now < end {
            try await Task.sleep(for: .milliseconds(100))
            all = (try? await bare.evaluateJavaScript("ENDED ? FOUND.join('|') : ''") as? String) ?? ""
        }
        #expect(udp.heard > 0 && tcp.heard > 0 && all.contains("page|") && all.contains("blob by number"), "\(udp.heard) \(tcp.heard) \(all)")
    }

    /// What pages rely on is as it was: the wall takes nothing else away, and gives nothing new.
    @Test func theRestOfThePageWorksAsBefore() async throws {
        let page = Running("""
        <a id=a href="#there">x</a><canvas id=c width=4 height=4></canvas><p id=there>y</p><script>
        const OUT = {}, ok = (f) => { try { return String(f()); } catch (e) { return 'threw ' + e.name; } };
        a.click(); OUT.hash = location.hash;
        OUT.trek = typeof trek.send; OUT.cookie = ok(() => '[' + document.cookie + ']'); OUT.origin = origin;
        OUT.secure = isSecureContext; OUT.media = typeof navigator.mediaDevices; OUT.storage = ok(() => localStorage.length);
        OUT.canvas = ok(() => c.getContext('2d').getImageData(0, 0, 1, 1).data.length);
        OUT.eval = ok(() => eval('1 + 1')); OUT.maths = typeof renderMathInElement;
        fetch('data:text/plain,hi').then((r) => r.text()).then((t) => { OUT.data = t; });
        const w = new Worker(URL.createObjectURL(new Blob(['postMessage("hi")']))); w.onmessage = (e) => { OUT.worker = e.data; };
        const i = new Image(); i.onload = () => { OUT.image = i.width; }; i.src = c.toDataURL();
        </script>
        """, scene: try await Self.scene())
        defer { page.close() }
        let said = try await page.ask("OUT.worker && OUT.image && OUT.data ? JSON.stringify(OUT, Object.keys(OUT).sort()) : null")
        #expect(said == ##"{"canvas":"4","cookie":"[]","data":"hi","eval":"2","hash":"#there","image":4,"maths":"function","media":"undefined","origin":"null","secure":false,"storage":"threw SecurityError","trek":"function","worker":"hi"}"##)
        // It goes nowhere: not to its own address again, nor another.
        _ = try await page.ask("location.reload(); location.href = 'http://page.invalid/x'; 'asked'")
        try await Task.sleep(for: .seconds(1))
        #expect(try await page.ask("OUT.worker + location.pathname") == "hi/")
    }

    @Test func onlyTheSitesInThePolicyAreOpen() throws {
        #expect(LivePageWall.open([]) == ["cdnjs.cloudflare.com", "fonts.googleapis.com", "fonts.gstatic.com", "tiles.openfreemap.org", "basemaps.cartocdn.com", "unpkg.com"])
        #expect(LivePageWall.open(["api.example.com", "localhost"]).last == "api.example.com")
        let rules = try #require(try JSONSerialization.jsonObject(with: Data(LivePageWall.rules(["api.example.com"]).utf8)) as? [[String: [String: String]]])
        #expect(rules.prefix(2).allSatisfy { $0["action"]?["type"] == "block" })
        #expect(rules.dropFirst(2).allSatisfy { $0["action"]?["type"] == "ignore-previous-rules" })
        #expect(rules.contains { $0["trigger"]?["url-filter"] == #"^https://api\.example\.com/"# })
        #expect(LivePage.external(URL(string: "http://page.invalid/a")) == nil, "a file beside the page is no link to Safari")
    }

    /// A page whose process ends (killed here, as iOS does for memory) is there again by itself,
    /// walled in as before, three times; then its card says it stopped.
    @Test(.timeLimit(.minutes(5))) func aPageThatCrashesComesBackThreeTimes() async throws {
        let page = Running("<p>x</p><script>const ID = String(Math.random()), PEER = typeof RTCPeerConnection;</script>", scene: try await Self.scene())
        defer { page.close() }
        var id = try await page.ask("ID")
        for _ in 0 ..< LivePageHealth.runsAgain {
            try end(page)
            id = try await page.ask("ID === '\(id)' ? null : ID")
            #expect(try await page.ask("PEER") == "undefined")
            #expect(page.line == nil || page.line != "This page stopped.")
        }
        try end(page)
        let late = ContinuousClock.now + .seconds(30)
        while page.line != "This page stopped.", .now < late { try await Task.sleep(for: .milliseconds(100)) }
        #expect(page.line == "This page stopped.")
    }

    /// Ends the process `page` runs in: its own, by its number.
    private func end(_ page: Running) throws {
        let web = try #require(Self.web(in: page.window))
        let pid = try #require(web.value(forKey: "_webProcessIdentifier") as? Int32)
        try #require(pid > 1)
        #expect(kill(pid, SIGKILL) == 0)
    }

    // MARK: Formulas

    /// The demo's question card, asking about maths.
    private static func mathsCard() throws -> String {
        let page = try #require(StudyTests.page(in: StudyDemo.first))
        let data = try #require(page.components(separatedBy: "\n").first { $0.hasPrefix("const DATA = ") })
        let asks = #"const DATA = {"answer":"B","difficulty":"","explanation":"The power rule: $\\int x^n\\,dx = \\frac{x^{n+1}}{n+1} + C$, so the area is $\\frac{1}{3}$.","kind":"question","language":"","options":["$\\frac{1}{2}$","$\\frac{1}{3}$","$\\sqrt{2}$","It costs $5 or $6"],"prompt":"What is the area under $f(x) = x^2$ from $0$ to $1$?\n\n$$\\int_0^1 x^2\\,dx$$","solution":"","source":"","step":"Step 1 of 4 · Integrals","targets":[],"type":"choice"};"#
        return page.replacingOccurrences(of: data, with: asks)
    }

    @Test func aStudyCardsFormulasAreTypeset() async throws {
        let page = Running(try Self.mathsCard(), scene: try await Self.scene(), size: CGSize(width: 393, height: 700))
        defer { page.close() }
        let inline = try await page.ask("document.querySelectorAll('.katex').length >= 6 ? [...document.querySelectorAll('.katex')].map((e) => e.getAttribute('aria-label')).join('|') : null")
        #expect(inline == #"f(x) = x^2|0|1|\frac{1}{2}|\frac{1}{3}|\sqrt{2}"#)
        #expect(try await page.ask("document.querySelector('.katex-display').getAttribute('aria-label')") == #"\int_0^1 x^2\,dx"#)
        #expect(try await page.ask("document.querySelector('.q').innerText.includes('$') ? 'source' : 'set'") == "set")
        #expect(try await page.ask("card.innerText.includes('It costs $5 or $6') ? 'kept' : 'lost'") == "kept", "money isn't maths")
        // Drawn in the text's colour, its baseline on the line's.
        #expect(try await page.ask("(() => { const i = document.querySelector('.katex > span'), s = getComputedStyle(i); return i.offsetWidth > 20 && s.backgroundColor === getComputedStyle(i.parentElement).color && s.webkitMaskImage.startsWith('url(\"data:image/png') ? 'drawn' : s.cssText })()") == "drawn")
        // What the answer brings is typeset as it's added.
        _ = try await page.ask("document.querySelectorAll('.opt')[1].click(); [...document.querySelectorAll('.btn')].find((b) => b.classList.contains('go')).click(); 'answered'")
        let why = try await page.ask("document.querySelector('.why .katex') ? [...document.querySelectorAll('.why .katex')].map((e) => e.getAttribute('aria-label')).join('|') : null", limit: 20)
        #expect(why == #"\int x^n\,dx = \frac{x^{n+1}}{n+1} + C|\frac{1}{3}"#)
    }

    @Test func formulasComeWithinBounds() {
        var left = LivePageMath.maxFormulas
        let out = LivePageMath.typeset([["a $x$ b", 16], ["no maths", 16], ["$\\nonsense{x}$", 16], ["$x", 16], [String(repeating: "x", count: 30_000) + "$x$", 16], "junk", ["$x$"], ["$y$", Double.infinity]] as [Any], left: &left)
        #expect(out.count == 8 && out.dropFirst().allSatisfy { $0 is NSNull })
        let pieces = out.first as? [Any]
        #expect(pieces?.count == 3 && pieces?[0] as? String == "a " && pieces?[2] as? String == " b")
        let formula = pieces?[1] as? [String: Any]
        #expect(formula?["tex"] as? String == "x" && (formula?["src"] as? String)?.hasPrefix("data:image/png;base64,") == true)
        left = 1
        let two = LivePageMath.typeset([["$x$ and $z$", 16]] as [Any], left: &left).first as? [Any]
        #expect(two?.count == 2 && two?.last as? String == " and $z$" && left == 0, "the rest stays as written")
        #expect(LivePageMath.typeset("junk", left: &left).isEmpty)
        #expect(LivePageMath.typeset(Array(repeating: ["x", 16] as [Any], count: 900), left: &left).count == LivePageMath.maxTexts)
    }

    /// With `TREK_PAGE_SHOTS=<dir>` in the simulator's environment, a study card with maths, light and dark.
    @Test(.enabled(if: ProcessInfo.processInfo.environment["TREK_PAGE_SHOTS"] != nil)) func pictures() async throws {
        let dir = URL(filePath: ProcessInfo.processInfo.environment["TREK_PAGE_SHOTS"]!)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        for dark in [false, true] {
            let page = Running(try Self.mathsCard(), scene: try await Self.scene(), dark: dark, size: CGSize(width: 393, height: 700))
            _ = try await page.ask("document.querySelector('.katex') ? 'x' : null")
            try await Task.sleep(for: .seconds(1))
            let image = UIGraphicsImageRenderer(bounds: page.window.bounds).image { _ in _ = page.window.drawHierarchy(in: page.window.bounds, afterScreenUpdates: true) }
            try image.pngData()?.write(to: dir.appending(path: "iphone study card maths \(dark ? "dark" : "light").png"))
            page.close()
        }
    }
}
