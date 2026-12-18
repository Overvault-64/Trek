// A sign-in page as Trek's fill script (`passwords.js`) sees it, small enough to hold in a test.
// stdin: [the script, the page's address, its markup as [tag, attributes, parent's id], steps].
// stdout: what `steps` evaluated to, JSON. `sent` is what the script told Trek.
const vm = require('vm');
const [script, address, markup, steps] = JSON.parse(require('fs').readFileSync(0, 'utf8'));
const all = [];
class Element {
  constructor(tag, attrs, parent) {
    this.tagName = tag.toUpperCase(); this.attrs = attrs; this.parentElement = parent;
    this.shadowRoot = null; this.isConnected = true; this.handlers = [];
    all.push(this);
  }
  getAttribute(n) { return n in this.attrs ? String(this.attrs[n]) : null; }
  get id() { return this.attrs.id || ''; }
  get name() { return this.attrs.name || ''; }
  get placeholder() { return this.attrs.placeholder || ''; }
  get autocomplete() { return this.attrs.autocomplete || ''; }
  get form() {
    if (this.attrs.form) return all.find((e) => e.id === this.attrs.form) || null;
    for (let p = this.parentElement; p; p = p.parentElement) if (p.tagName === 'FORM') return p;
    return null;
  }
  getBoundingClientRect() { return this.attrs.gone ? { width: 0, height: 0 } : { width: 200, height: 30 }; }
  querySelectorAll(sel) { return find(sel).filter((e) => { for (let p = e.parentElement; p; p = p.parentElement) if (p === this) return true; return false; }); }
  focus() { this.dispatchEvent({ type: 'focus' }); }
  addEventListener(kind, f) { this.handlers.push([kind, f]); }
  dispatchEvent(e) { for (const [kind, f] of this.handlers) if (kind === e.type) f.call(this, e); }
}
class HTMLInputElement extends Element {
  constructor(...a) { super(...a); this.held = ''; }
  get value() { return this.held; }
  set value(v) { this.held = String(v); }
  get type() { const t = (this.attrs.type || 'text').toLowerCase(); return ['password', 'email', 'tel', 'number', 'text', 'submit', 'image', 'hidden'].includes(t) ? t : 'text'; }
}
class HTMLButtonElement extends Element {
  get type() { const t = (this.attrs.type || '').toLowerCase(); return ['button', 'reset'].includes(t) ? t : 'submit'; }
}
class HTMLFormElement extends Element {
  // The controls by the form itself; a control called `action` hides the property, as in a page.
  get elements() { return all.filter((e) => e.form === this && e.type !== 'image'); }
  get action() { return this.elements.find((e) => e.name === 'action') || new URL(this.attrs.action || '', address).href; }
}
const find = (sel) => {
  if (sel === '*') return all.slice();
  const m = /^([a-z]*)(?:\[([a-z-]+)=([a-z]+)\])?$/.exec(sel);
  if (!m) return [];
  return all.filter((e) => (!m[1] || e.tagName === m[1].toUpperCase()) && (!m[2] || (e[m[2]] ?? e.attrs[m[2]]) === m[3]));
};
for (const [tag, attrs, parent] of markup) {
  const Kind = tag === 'input' ? HTMLInputElement : tag === 'button' ? HTMLButtonElement : tag === 'form' ? HTMLFormElement : Element;
  new Kind(tag, attrs, parent ? all.find((e) => e.id === parent) : null);
}
const sent = [];
const url = new URL(address);
const sandbox = {
  Element, HTMLInputElement, HTMLFormElement, HTMLTextAreaElement: class {}, URL, JSON, Date, Set, sent, console,
  location: { href: url.href, protocol: url.protocol, origin: url.origin },
  document: {
    baseURI: address, readyState: 'complete', documentElement: null, addEventListener() {},
    querySelectorAll: find, querySelector: (sel) => find(sel)[0] || null,
  },
  Event: class { constructor(type) { this.type = type; } },
  InputEvent: class { constructor(type) { this.type = type; } },
  MutationObserver: class { observe() {} disconnect() {} },
  getComputedStyle: () => ({ visibility: 'visible', display: 'block', opacity: '1' }),
  addEventListener() {}, setTimeout() {}, clearTimeout() {}, navigator: {},
  webkit: { messageHandlers: {
    trekPasswords: { postMessage: (m) => sent.push(JSON.parse(m)) },
    trekPayments: { postMessage: (m) => sent.push(JSON.parse(m)) },
  } },
  el: (id) => all.find((e) => e.id === id),
};
// An address that ends in `#in-a-frame` is a frame's: the page around it is another window.
sandbox.window = sandbox; sandbox.top = url.hash === '#in-a-frame' ? {} : sandbox;
const ctx = vm.createContext(sandbox);
vm.runInContext(script, ctx);
const out = vm.runInContext(steps, ctx);
process.stdout.write(JSON.stringify(out === undefined ? null : out));
