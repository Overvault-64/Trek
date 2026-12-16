import UIKit
import WebKit

/// Formulas in a page that asks for Trek's own KaTeX (a study card: `/_trek/katex/…`). The Mac
/// serves those files; the phone has no copy, so the page's `renderMathInElement` is Trek's here:
/// it hands over the text, Trek finds the formulas and draws them as it draws an answer's
/// (`MathDetect`, `MathRender`), and each comes back as a picture's bytes. Nothing is loaded and
/// the page's policy stays as it is (pictures from `data:` are in it). A formula Trek can't draw
/// keeps its source, as in an answer.
enum LivePageMath {
    static let channel = "trekMath"

    /// Whether a page asks for the bundled KaTeX.
    static func wanted(_ html: String) -> Bool { html.contains("/_trek/katex/") }

    /// Bounds on what a page may ask for: texts at a time, a text's length, a formula's, and
    /// formulas drawn for one page.
    nonisolated static let maxTexts = 200, maxText = 20_000, maxTeX = 2000, maxFormulas = 400

    /// What `body` (`[[text, size in px]…]`) becomes: for each text its pieces in order, words or
    /// a formula, or null where there's none to draw. `left` is how many formulas the page may
    /// still have drawn.
    static func typeset(_ body: Any, left: inout Int) -> [Any] {
        guard let texts = body as? [Any] else { return [] }
        return texts.prefix(maxTexts).map { item -> Any in
            guard let item = item as? [Any], item.count == 2, let text = item[0] as? String, text.utf8.count <= maxText,
                  let px = (item[1] as? NSNumber)?.doubleValue, px.isFinite else { return NSNull() }
            return pieces(text, px: min(max(px, 6), 60), left: &left) ?? NSNull()
        }
    }

    private static func pieces(_ text: String, px: CGFloat, left: inout Int) -> [Any]? {
        let b = Array(text.utf8)
        var out: [Any] = [], at = 0, drawn = false
        for region in MathDetect.regions(b) where region.closed {
            let tex = region.tex(b), display = region.delim == .dollars || region.delim == .bracket
            guard left > 0, tex.utf8.count <= maxTeX else { continue }
            left -= 1
            guard let math = MathRender.image(tex, display: display, em: px * MathRender.scale),
                  let png = math.image.pngData() else { continue }
            if region.range.lowerBound > at { out.append(String(decoding: b[at ..< region.range.lowerBound], as: UTF8.self)) }
            at = region.range.upperBound
            drawn = true
            out.append([
                "src": "data:image/png;base64," + png.base64EncodedString(),
                "w": Double(math.image.size.width), "h": Double(math.image.size.height), "d": Double(math.baseline),
                "display": display, "tex": tex.trimmingCharacters(in: .whitespacesAndNewlines),
            ] as [String: Any])
        }
        guard drawn else { return nil }
        if at < b.count { out.append(String(decoding: b[at...], as: UTF8.self)) }
        return out
    }

    /// The page's `renderMathInElement`, in the page's world. A formula is a box masked by its
    /// picture and filled with the text's colour, so it follows Night and Paper by itself; it sits
    /// on the line's baseline, and a wide one scrolls sideways.
    static let script = #"""
    (() => {
      const h = window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.trekMath;
      if (!h) return;
      const SKIP = /^(SCRIPT|NOSCRIPT|STYLE|TEXTAREA|PRE|CODE|OPTION|TEMPLATE|SVG)$/i;
      const box = (p) => {
        const s = document.createElement('span'), i = document.createElement('span');
        s.className = p.display ? 'katex-display' : 'katex';
        s.setAttribute('role', 'math');
        s.setAttribute('aria-label', p.tex);
        s.style.cssText = p.display ? 'display:block;margin:.6em 0;text-align:center;overflow-x:auto;overflow-y:hidden' : 'display:inline-block;max-width:100%;overflow-x:auto;overflow-y:hidden;vertical-align:' + -p.d + 'px';
        const m = 'url("' + p.src + '") 0 0/100% 100% no-repeat';
        i.style.cssText = 'display:' + (p.display ? 'inline-block' : 'block') + ';width:' + p.w + 'px;height:' + p.h + 'px;background:currentColor;-webkit-mask:' + m + ';mask:' + m;
        s.append(i);
        return s;
      };
      const render = (root) => {
        const found = [], walk = (n) => {
          if (n.nodeType === 3) { if (/[$]|\\[(\[]/.test(n.nodeValue)) found.push(n); return; }
          if (n.nodeType !== 1 || SKIP.test(n.nodeName) || n.classList.contains('katex') || n.classList.contains('katex-display')) return;
          for (const c of [...n.childNodes]) walk(c);
        };
        if (!root) return;
        walk(root);
        for (let i = 0; i < found.length; i += 100) {
          const part = found.slice(i, i + 100), was = part.map((n) => n.nodeValue);
          h.postMessage(part.map((n) => [n.nodeValue, parseFloat(getComputedStyle(n.parentElement || root).fontSize) || 16])).then((all) => {
            part.forEach((n, j) => {
              // Changed or gone since: left as it is.
              if (!all[j] || !n.parentNode || n.nodeValue !== was[j]) return;
              n.replaceWith(...all[j].map((p) => typeof p === 'string' ? document.createTextNode(p) : box(p)));
            });
          }, () => {});
        }
      };
      try { Object.defineProperty(window, 'renderMathInElement', { value: render, writable: true, configurable: true }); } catch (_) {}
    })();
    """#
}
