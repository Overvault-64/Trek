// Saved passwords in Trek's Browser (macOS): this script runs in a content world of Trek's own
// (`TrekPasswords`), so the page's scripts can't see it, call it, or replace what it uses. The
// page's DOM is shared; nothing else is. It is in every frame, and in a frame it only waits to be
// called for an agent's fill there (`__trekFillRef`): it reads nothing and tells Trek nothing.
//
// It tells Trek three things, as text, through the one handler that exists in this world
// (`trekPasswords`; WebKit says which frame and origin each message came from, so nothing here
// is believed about where it runs):
//   {kind: "fields", password, username}  the page has a password field (or a user-name field
//                                          of a sign-in) the user can see: Trek may offer to fill
//   {kind: "username", username}           a sign-in's first step, the account without the
//                                          password (it is remembered for the next step)
//   {kind: "submitted", username, password} the user sent a password: Trek may offer to save it
// A submission counts only from the user's own input (a trusted click or Enter, or a submit while
// the page has the user's activation), never from an event the page's script made up: WebKit
// marks the submit a script's `button.click()` or `requestSubmit()` causes as trusted, so a submit
// needs the user's activation too.
//
// It fills only when Trek calls it in this world: `__trekFill` after the user picked an account on
// Trek's own bar and Touch ID confirmed it, `__trekFillRef` after they allowed an agent's
// `browser_fill_secret`. Never by itself, and only while the page is still at the origin Trek named.
//
// With the user's setting off (`__trekKeep` is false) it is here for an agent's fills alone: what
// the user types and sends is never read.
(() => {
  if (globalThis.__trekPasswords) return;
  globalThis.__trekPasswords = true;
  const keep = globalThis.__trekKeep !== false;
  // When this document began, by this world's own clock.
  const born = Date.now();
  const handler = globalThis.webkit && webkit.messageHandlers && webkit.messageHandlers.trekPasswords;
  if (!handler) return;
  // Only the page itself offers, saves and reports; a frame fills when Trek names it.
  const top = window.top === window;
  const post = (m) => { if (!top) return; try { handler.postMessage(JSON.stringify(m)); } catch (_) {} };
  // Taken now, from this world's own prototypes: the page can't swap them in this world.
  const valueSetter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set;
  // A page of the site itself: a `blob:` page a script made has the site's origin too, and is
  // whatever that script wrote.
  const web = /^https?:$/.test(location.protocol);
  const USER_HINT = /user|login|email|e-mail|account|identifier|phone/i;

  function visible(el) {
    if (!el || el.disabled || el.readOnly) return false;
    const r = el.getBoundingClientRect();
    if (r.width < 4 || r.height < 4) return false;
    const s = getComputedStyle(el);
    return s.visibility !== 'hidden' && s.display !== 'none' && Number(s.opacity) > 0.05;
  }
  const passwordFields = () =>
    web ? [...document.querySelectorAll('input[type=password]')].filter(visible) : [];
  function isUserField(el) {
    if (!el || el.tagName !== 'INPUT') return false;
    const t = (el.type || 'text').toLowerCase();
    if (!['text', 'email', 'tel', ''].includes(t)) return false;
    const auto = (el.autocomplete || '').toLowerCase();
    if (auto.includes('username') || auto.includes('email') || auto.includes('webauthn')) return true;
    if (t === 'email') return true;
    return USER_HINT.test(`${el.name} ${el.id} ${el.getAttribute('aria-label') || ''} ${el.placeholder || ''}`);
  }
  // The user-name field that goes with password field `pw`: the last visible one before it in
  // its form (or the document, for a page without forms).
  function userFieldFor(pw) {
    const scope = (pw && pw.form) || document;
    const inputs = [...scope.querySelectorAll('input')].filter(visible);
    const at = pw ? inputs.indexOf(pw) : inputs.length;
    const before = inputs.slice(0, at < 0 ? inputs.length : at).reverse();
    return before.find(isUserField) || before.find((el) =>
      ['text', 'email', 'tel'].includes((el.type || 'text').toLowerCase())) || null;
  }
  function loneUserField() {
    if (!web) return null;
    return [...document.querySelectorAll('input')].filter(visible).find(isUserField) || null;
  }

  // What this document has been through, kept in this world (so a page the back/forward cache
  // brings back still has it): an agent ran a script in it (Trek fills such a page only after a
  // reload), and Trek filled a password into it.
  let scripted = false;
  let filledHere = false;
  // What an agent had Trek fill: never offered to be saved as the user's.
  const given = new Set();
  // Its answer says whether the page holds what Trek filled: the panel may not have heard yet.
  globalThis.__trekScripted = () => { scripted = true; said = ''; report(); return globalThis.__trekHolds(); };
  globalThis.__trekHolds = () => (filledHere ? 'filled' : 'ok');
  let said = '';
  function report() {
    if (!top) return;
    const pw = passwordFields();
    const user = pw.length ? userFieldFor(pw[0]) : loneUserField();
    const now = JSON.stringify({ kind: 'fields', password: pw.length > 0, username: !!user, scripted, filled: filledHere, born });
    if (now !== said) { said = now; post(JSON.parse(now)); }
  }
  let timer = 0;
  const soon = () => { clearTimeout(timer); timer = setTimeout(report, 250); };
  if (top) {
    new MutationObserver(soon).observe(document, { subtree: true, childList: true, attributes: true, attributeFilter: ['type', 'style', 'class', 'hidden'] });
    addEventListener('DOMContentLoaded', report);
    addEventListener('load', report);
    addEventListener('pageshow', () => { said = ''; report(); });
  }

  // What the user sent. Once per value: a click on Sign In and the submit it causes are one.
  let sent = '';
  let gesture = 0;
  for (const kind of ['pointerdown', 'keydown']) {
    addEventListener(kind, (e) => { if (e.isTrusted) gesture = Date.now(); }, true);
  }
  const activated = () => (navigator.userActivation
    ? navigator.userActivation.isActive
    : Date.now() - gesture < 5000);
  function capture(e) {
    if (!top || !keep || !e.isTrusted) return;
    if (e.type === 'submit' && !activated()) return;
    const pw = passwordFields().find((f) => f.value);
    if (pw) {
      if (pw.value.length > 4096 || given.has(pw.value)) return;
      const user = userFieldFor(pw);
      const key = `${user ? user.value : ''}\u0000${pw.value}`;
      if (key === sent) return;
      sent = key;
      // A new-password form (sign-up, change) names the new one: the last filled password field.
      const filled = passwordFields().filter((f) => f.value);
      const chosen = filled.length > 1 ? filled[filled.length - 1] : pw;
      post({ kind: 'submitted', username: user ? user.value.slice(0, 4096) : '', password: chosen.value });
      return;
    }
    const user = loneUserField();
    if (user && user.value && !given.has(user.value)) post({ kind: 'username', username: user.value.slice(0, 4096) });
  }
  document.addEventListener('submit', capture, true);
  document.addEventListener('click', (e) => {
    const b = e.target instanceof Element && e.target.closest('button, input[type=submit], input[type=image], [role=button]');
    if (b && !(b.type && ['button', 'reset'].includes(b.type) && b.tagName === 'INPUT')) capture(e);
  }, true);
  document.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' && e.target instanceof HTMLInputElement) capture(e);
  }, true);

  function put(el, value) {
    el.focus();
    valueSetter.call(el, value);
    el.dispatchEvent(new InputEvent('input', { bubbles: true, inputType: 'insertReplacementText', data: value }));
    el.dispatchEvent(new Event('change', { bubbles: true }));
  }
  // Fill the account Trek's user picked: `expected` is the origin Trek offered it for.
  globalThis.__trekFill = (expected, username, password) => {
    if (!web || location.origin !== expected || window.top !== window) return 'moved';
    if (scripted) return 'scripted';
    const pw = passwordFields()[0] || null;
    const user = pw ? userFieldFor(pw) : loneUserField();
    if (!pw && !user) return 'none';
    if (user && username) put(user, username);
    if (pw) put(pw, password);
    sent = `${username}\u0000${password}`;
    if (pw) filledHere = true;
    return pw ? 'filled' : 'username';
  };

  // ---- an agent's fill (`browser_fill_secret`) ----------------------------------------------
  const OTP_HINT = /one.?time|otp|2fa|mfa|two.?factor|verification|passcode|security.?code|auth.?code|\bcode\b/i;
  const words = (el) => `${el.name} ${el.id} ${el.getAttribute('aria-label') || ''} ${el.placeholder || ''}`;
  // The kind of sign-in field `el` is, by what the element itself says.
  function isKind(el, kind) {
    const type = (el.type || 'text').toLowerCase();
    const auto = (el.autocomplete || '').toLowerCase();
    const code = auto.includes('one-time-code');
    if (kind === 'password') return type === 'password' && !code;
    if (kind === 'otp') {
      return ['text', 'tel', 'number', 'password', ''].includes(type) && (code || OTP_HINT.test(words(el)));
    }
    if (kind !== 'username' || type === 'password' || code) return false;
    const pw = passwordFields()[0];
    return isUserField(el) || (!!pw && userFieldFor(pw) === el);
  }
  // The elements a ref names, in this document and its open shadow roots.
  function named(ref) {
    if (!/^e\d{1,9}$/.test(ref)) return [];
    const out = [];
    const look = (root) => {
      for (const el of root.querySelectorAll('*')) {
        if (el.getAttribute('data-trek-ref') === ref) out.push(el);
        if (el.shadowRoot) look(el.shadowRoot);
      }
    };
    look(document);
    return out;
  }
  // The other origins `el`'s form can be sent to, sorted: its own address, and those its buttons
  // give. Read as attributes, resolved here: a field called `action` hides the form's property.
  const controlsOf = Object.getOwnPropertyDescriptor(HTMLFormElement.prototype, 'elements').get;
  function sends(el) {
    const form = el.form;
    if (!form) return '';
    const given = [form.getAttribute('action')];
    const buttons = [...controlsOf.call(form), ...document.querySelectorAll('input[type=image]')];
    // Only a button that submits sends the form where it says.
    const submits = (b) => b.form === form && (b.type === 'submit' || b.type === 'image');
    for (const b of buttons) if (submits(b)) given.push(b.getAttribute('formaction'));
    const out = new Set();
    for (const a of given) {
      if (a === null || !a.trim()) continue;
      let to = '';
      try { to = new URL(a, document.baseURI); } catch (_) { continue; }
      if (to.protocol !== 'javascript:' && to.origin !== location.origin) {
        out.add(to.origin === 'null' ? to.protocol : to.origin);
      }
    }
    return [...out].sort().join(' ');
  }
  // `value` null: say whether Trek could (`ok`, with where else the form is sent), before the user
  // is asked. `asked`: what that was then, which the user said yes to, in `page`, this one's
  // `born`: another page of the site may have come since. `framed` ('yes'): Trek means this
  // frame, which WebKit ran this in, and `expected` is the frame's own origin (the user was shown
  // it); the answer to the first question then says which document this is (`ok#<born>`). The
  // page's own frame fills only when Trek means the page, and a frame only when it means a frame.
  globalThis.__trekFillRef = (expected, ref, kind, value, asked, page, framed) => {
    // The page itself, unless Trek says it means this frame; and whichever this document was when
    // it began, it still is.
    const inFrame = window.top !== window;
    if (!web || location.origin !== expected || inFrame === top || inFrame !== (framed === 'yes')) return 'moved';
    if (value !== null && page !== String(born)) return 'moved';
    if (scripted) return 'scripted';
    const hits = named(ref);
    // The page can copy a ref onto another element: one that names two names neither.
    if (hits.length !== 1) return hits.length ? 'copied' : 'none';
    const el = hits[0];
    if (!(el instanceof HTMLInputElement) || !isKind(el, kind)) return 'kind';
    if (!visible(el)) return 'hidden';
    const to = sends(el);
    if (value === null) return (top ? 'ok' : `ok#${born}`) + (to ? ` ${to}` : '');
    if (to !== asked) return 'sends';
    // The page hears the focus before anything is in the field, and may change the form then.
    el.focus();
    const still = named(ref);
    if (still.length !== 1 || still[0] !== el || !isKind(el, kind) || !visible(el)) return 'none';
    if (sends(el) !== asked) return 'sends';
    given.add(value);
    filledHere = true;
    put(el, value);
    said = '';
    report();
    // The page's own handlers ran: one that emptied the field, or took it away, has no sign-in.
    return el.isConnected && el.value ? 'filled' : 'cleared';
  };
  // Trek filled a payment into this document (`payments.js`): it counts as filled, also when the
  // back/forward cache brings it back.
  globalThis.__trekMarkFilled = () => { filledHere = true; said = ''; report(); return 'ok'; };
  report();
})();
