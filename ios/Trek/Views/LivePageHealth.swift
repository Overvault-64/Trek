import SwiftUI

/// Whether a page is getting anywhere, so its card never stays blank without a word. The Mac's
/// (`artifact::watch` in trek-core, whose test holds the script and the sentences here to its
/// own): `watch` runs before the page's scripts, in Trek's own world, and reports what happened;
/// `line` is what the card says of it, in Trek's words, and `details` the page's own, folded
/// away. A page that's only slow is never called broken.
nonisolated struct LivePageHealth: Equatable {
    enum State: String { case shown, slow, blank }
    enum Trouble: Equatable {
        /// A script or stylesheet didn't arrive: its address, if it had one.
        case load(String)
        /// The page's own code failed: what the engine said, if it said.
        case script(String)
    }

    private(set) var state: State?
    private(set) var troubles: [Trouble] = []
    private var silent = false
    private var stopped = false

    /// A page whose process ends is run again by itself this many times, then said to have stopped.
    static let runsAgain = 3
    static let maxTroubles = 8
    static let maxText = 300
    /// A page that has said nothing at all after this long gets a word too.
    static let silentAfter: Duration = .seconds(10)

    /// Takes a message from `watch`, if it's one.
    mutating func hear(_ body: [String: Any]) {
        switch body["t"] as? String {
        case "state":
            guard let said = (body["v"] as? String).flatMap(State.init) else { return }
            state = said
        case "trouble":
            guard let text = body["m"] as? String else { return }
            let trouble: Trouble
            switch body["k"] as? String {
            // A file beside the page (there is none): its own name.
            case "load": trouble = .load(Self.plain(text.replacingOccurrences(of: LivePageWall.address.absoluteString, with: "", options: .anchored)))
            case "script": trouble = .script(Self.plain(text))
            default: return
            }
            guard troubles.count < Self.maxTroubles, !troubles.contains(trouble) else { return }
            troubles.append(trouble)
        default:
            return
        }
        silent = false
    }

    /// Any other word from the page: it's answering.
    mutating func answered() { silent = false }
    /// `silentAfter` went by without a word.
    mutating func unanswered() { silent = true }
    /// The process the page ran in ended, and isn't started again by itself.
    mutating func ended() { stopped = true }

    /// What the card says under the page: nothing for a page that's fine.
    var line: String? {
        let shown = state == .shown
        if stopped { return "This page stopped." }
        // What didn't load explains the script that then failed for want of it.
        if troubles.contains(where: { if case .load = $0 { true } else { false } }) {
            return shown ? "Part of this page couldn’t load." : "This page couldn’t load what it needs."
        }
        if !troubles.isEmpty {
            return shown ? "Part of this page didn’t run." : "This page ran into a problem before it could show anything."
        }
        return switch state {
        case .slow: "Still loading…"
        case .blank: "Nothing has shown on this page yet."
        default: silent ? "This page isn’t answering yet." : nil
        }
    }

    /// What's behind "Details", a line each: the page's own words, as plain text. Nothing when
    /// there's no more to say than the line does: WebKit keeps the words of an error to itself for
    /// a page with no address of its own, as these are.
    var details: [String] {
        troubles.compactMap {
            switch $0 {
            case .load(""): nil
            case .load(let url): "Didn’t load: \(url)"
            case .script(let m): m.isEmpty || m.hasPrefix("Script error.") ? nil : m
            }
        }
    }

    /// The page's own words as one short line.
    private static func plain(_ text: String) -> String {
        let spaced = String(String.UnicodeScalarView(text.unicodeScalars.prefix(maxText).map { $0.properties.generalCategory == .control ? " " : $0 }))
        return spaced.split(whereSeparator: \.isWhitespace).joined(separator: " ")
    }

    /// Run first, in Trek's own world, where the page can't reach it (`LivePage.bootstrap`).
    static let script = "(\n" + watch + "\n)((o) => { try { window.webkit.messageHandlers.trek.postMessage(o); } catch (_) {} });"

    /// The Mac's script, line for line (`artifact::watch::WATCH_JS`).
    static let watch = #"""
    ((post) => {
      const now = Date.now.bind(Date), wait = window.setTimeout, style = window.getComputedStyle;
      const bare = Object.create;
      // A load the policy stopped, as the engine reports it (a report the page makes up isn't
      // trusted): the card asks the user about its host. Each site once, a few dozen sites a page.
      let reports = 0;
      const reported = bare(null);
      document.addEventListener('securitypolicyviolation', (e) => {
        if (!e.isTrusted || reports >= 40) return;
        const u = e.blockedURI;
        if (typeof u !== 'string' || u.length > 2048 || !/^(https|wss):\/\/[^\/?#]/.test(u)) return;
        const site = /^[a-z]+:\/\/[^\/?#]*/.exec(u)[0];
        if (reported[site]) return;
        reported[site] = true;
        reports++;
        post({ t: 'blocked', u });
      }, true);
      // What went wrong, each thing once: `script` (the page's own code failed) or `load` (a script
      // or stylesheet didn't arrive).
      let troubles = 0;
      const told = bare(null);
      const tell = (k, what) => {
        let m = '';
        try { m = String(what).replace(/[\u0000-\u001f\u007f-\u009f\u2028\u2029]+/g, ' ').trim().slice(0, 300).replace(/[\ud800-\udbff]$/, ''); } catch (_) {}
        if (troubles >= 8 || told[k + m]) return;
        told[k + m] = true;
        troubles++;
        post({ t: 'trouble', k, m });
      };
      window.addEventListener('error', (e) => {
        if (!e.isTrusted) return;
        const el = e.target;
        if (el && el !== window && el.nodeType === 1) {
          const tag = String(el.nodeName).toUpperCase();
          // Trek's own file (a study card's formulas): the page reads without it, where there's none.
          const own = el.getAttribute && (el.getAttribute('src') || el.getAttribute('href'));
          if (own && own.indexOf('/_trek/') === 0) return;
          if (tag === 'SCRIPT') tell('load', el.src || '');
          else if (tag === 'LINK' && /\bstylesheet\b/i.test(el.rel)) tell('load', el.href || '');
          return;
        }
        // The browser's own note that a layout took two goes; nothing failed.
        if (/ResizeObserver loop/.test(e.message)) return;
        // An error the page dealt with itself isn't one.
        wait(() => { if (!e.defaultPrevented) tell('script', (e.message || '') + (e.lineno > 0 && e.message ? ' (line ' + e.lineno + ')' : '')); }, 0);
      }, true);
      window.addEventListener('unhandledrejection', (e) => {
        if (!e.isTrusted) return;
        wait(() => {
          if (e.defaultPrevented) return;
          let name = '', m = '';
          try { const r = e.reason; name = r && r.name; m = r && r.message ? (name ? name + ': ' : '') + r.message : r == null ? '' : r; } catch (_) {}
          // Something called off, or a sound that waits for a click.
          if (name === 'AbortError' || name === 'NotAllowedError') return;
          tell('script', m);
        }, 0);
      }, true);
      // Whether the page has anything to see: words, a picture, a control, a drawing, a box with a
      // look of its own. One empty panel isn't something; what sits in it would have been.
      const NEVER = /^(SCRIPT|STYLE|TEMPLATE|NOSCRIPT|LINK|META|TITLE|HEAD|BR|WBR)$/;
      const ALONE = /^(CANVAS|VIDEO|AUDIO|IFRAME|INPUT|BUTTON|TEXTAREA|SELECT|PROGRESS|METER|HR|OBJECT|EMBED|MATH)$/;
      const DRAWN = /^(PATH|RECT|CIRCLE|ELLIPSE|LINE|POLYLINE|POLYGON|TEXT|IMAGE|USE)$/;
      const clear = (c) => !c || c === 'transparent' || /[,\/]\s*0(\.0+)?%?\s*\)$/.test(c);
      const shows = () => {
        let left = 4000, boxes = 0;
        const seen = (r) => r.width > 0 && r.height > 0 && r.right > 0 && r.bottom + (window.scrollY || 0) > 0;
        const walk = (e) => {
          if (--left < 0) return true;
          const name = String(e.nodeName).toUpperCase();
          if (NEVER.test(name)) return false;
          const s = style(e);
          if (s.display === 'none' || s.opacity === '0') return false;
          const r = e.getBoundingClientRect(), open = s.visibility === 'visible', on = open && seen(r);
          if (on && ALONE.test(name)) return true;
          if (on && name === 'IMG') return e.naturalWidth > 0 || (e.complete && !!e.alt);
          if (open && DRAWN.test(name) && e.namespaceURI === 'http://www.w3.org/2000/svg' && (r.width > 0 || r.height > 0)) return true;
          let inside = 0;
          for (let n = e.firstChild; n; n = n.nextSibling) {
            if (n.nodeType === 1) {
              inside++;
              if (walk(n)) return true;
            } else if (n.nodeType === 3 && open && /\S/.test(n.nodeValue)) {
              const range = document.createRange();
              range.selectNodeContents(n);
              if (seen(range.getBoundingClientRect())) return true;
            }
          }
          if (e.shadowRoot) {
            for (const c of e.shadowRoot.children) if (walk(c)) return true;
            return false;
          }
          if (!on || inside || e === document.body) return false;
          if (name.indexOf('-') > 0) return true;
          if (s.backgroundImage !== 'none' || s.animationName !== 'none') return true;
          for (const p of ['::before', '::after']) {
            const c = style(e, p).content;
            if (c && c !== 'none' && c !== 'normal') return true;
          }
          const edge = ['Top', 'Right', 'Bottom', 'Left'].some((d) => parseFloat(s['border' + d + 'Width']) > 0 && !clear(s['border' + d + 'Color']));
          return (edge || s.boxShadow !== 'none' || !clear(s.backgroundColor)) && ++boxes > 1;
        };
        return !!document.body && walk(document.body);
      };
      const born = now();
      let loaded = null, state = '';
      const look = () => {
        const at = now();
        let on = true;
        // A view with no width yet has laid nothing out.
        if (window.innerWidth <= 1) on = false;
        else {
          try { on = shows(); } catch (_) {}
          const is = on ? 'shown' : loaded !== null ? (at - loaded >= 4000 ? 'blank' : '') : at - born >= 5000 ? 'slow' : '';
          if (is && is !== state) { state = is; post({ t: 'state', v: is }); }
        }
        if (!on && at - born < 600000) wait(look, at - born < 15000 ? 400 : 2000);
      };
      window.addEventListener('load', () => { loaded = now(); });
      wait(look, 200);
    })
    """#
}

/// The line under a page that failed or has nothing to see yet, with a way to run it again and
/// the page's own words behind "Details".
struct LivePageHealthLine: View {
    var line: String
    var details: [String]
    var size: CGFloat
    var runAgain: () -> Void

    @State private var open = false

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            ViewThatFits(in: .horizontal) {
                HStack(spacing: 14) { text.fixedSize(); Spacer(minLength: 0); buttons }
                VStack(alignment: .leading, spacing: 2) { text; HStack(spacing: 18) { buttons } }
            }
            if open, !details.isEmpty {
                VStack(alignment: .leading, spacing: 3) {
                    ForEach(Array(details.enumerated()), id: \.offset) { _, detail in
                        Text(verbatim: detail)
                            .scaledFont(size * 0.75, design: .monospaced)
                            .foregroundStyle(Trek.muted)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .textSelection(.enabled)
                .accessibilityIdentifier("page-details")
            }
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 7)
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .contain)
    }

    private var text: some View {
        Text(verbatim: line)
            .scaledFont(size * 0.82)
            .foregroundStyle(Trek.muted)
            .accessibilityIdentifier("page-health")
    }

    @ViewBuilder private var buttons: some View {
        LivePageQuietButton(title: "Run again", size: size) {
            open = false
            runAgain()
        }
        if !details.isEmpty {
            LivePageQuietButton(title: open ? "Hide details" : "Details", size: size) { open.toggle() }
        }
    }
}

/// A word to tap in a quiet line.
struct LivePageQuietButton: View {
    var title: String
    var size: CGFloat
    var action: () -> Void

    var body: some View {
        Button(action: action) {
            Text(title)
                .scaledFont(size * 0.82, weight: .medium)
                .foregroundStyle(Trek.foreground.opacity(0.85))
                .lineLimit(1)
                .fixedSize()
                .frame(minHeight: 30)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }
}

/// A block there's nothing to run of: one quiet line saying why, and its code a tap away.
struct LivePageFolded: View {
    var text: String
    var code: String
    var size: CGFloat

    @State private var open = false
    @Environment(AppModel.self) private var model: AppModel?

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(verbatim: text)
                .scaledFont(size * 0.82)
                .foregroundStyle(Trek.muted)
                .fixedSize(horizontal: false, vertical: true)
            HStack(spacing: 18) {
                LivePageQuietButton(title: "Copy code", size: size) {
                    UIPasteboard.general.string = code
                    model?.show("HTML copied")
                }
                LivePageQuietButton(title: "Show code", size: size) { open = true }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .sheet(isPresented: $open) { LongTextSheet(title: "Page source", text: code) }
    }
}
