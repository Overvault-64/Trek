// An interactive page an agent wrote (a `trek-html` block), in an answer read from a browser: a
// calm card with the page's title that says it's on the computer, its code folded away.
//
// It isn't run here, on purpose. The Mac and the iPhone run one in a web view of its own, with
// WebRTC switched off in the engine, every navigation the app's to refuse and its connections
// held to a list. A frame in this page can have none of those: a policy doesn't stop a peer
// connection or a frame sending itself away with what it has read, and a script that never ends
// can take this page, which holds the connection to the computer, down with it.

import { el, icon } from './viz-dom.js';
import { copyText } from './copy.js';
import { questionWords } from './viz-read.js';

const CUT = 80;
/** The most code shown at once; "Copy" has all of it. */
const SHOWN = 64 * 1024;

/** A page's title: its `<title>`, else its first heading, as text. */
export function pageTitle(html) {
  // Found by `indexOf`, so a page of nothing but openings still reads in linear time.
  const lower = html.replace(/[A-Z]+/g, (s) => s.toLowerCase());
  for (const tag of ['title', 'h1', 'h2', 'h3']) {
    let at = lower.indexOf(`<${tag}`);
    while (at >= 0 && !/[\s>/]/.test(lower[at + tag.length + 1] ?? '')) at = lower.indexOf(`<${tag}`, at + 1);
    if (at < 0) continue;
    const start = lower.indexOf('>', at) + 1;
    const end = start ? lower.indexOf(`</${tag}`, start) : -1;
    if (end < 0) continue;
    const text = entities(html.slice(start, Math.min(end, start + 2000)).replace(/<[^<>]*>/g, ' ')).replace(/\s+/g, ' ').trim();
    if (text) return text.length > CUT ? `${[...text].slice(0, CUT - 1).join('').trimEnd()}…` : text;
  }
  return '';
}

const NAMED = { amp: '&', lt: '<', gt: '>', quot: '"', apos: "'", nbsp: ' ', mdash: '—', ndash: '–', hellip: '…', middot: '·', times: '×' };

function entities(text) {
  return text.replace(/&(#x[0-9a-f]{1,6}|#[0-9]{1,7}|[a-z]{2,8});/gi, (all, name) => {
    if (name[0] !== '#') return NAMED[name] ?? all;
    const code = /^#x/i.test(name) ? parseInt(name.slice(2), 16) : Number(name.slice(1));
    return code > 0 && code <= 0x10ffff && !(code >= 0xd800 && code < 0xe000) ? String.fromCodePoint(code) : all;
  });
}

/** The question of a card Trek drew for a tutor (`study_card.html`), in its words; null for any
 * other page. Its code holds the answer, so it's never shown. */
export function studyWords(html) {
  if (!html.slice(0, 2048).includes('name="trek-bare"') || !/question:\s*"Question"/.test(html)) return null;
  const at = /\bDATA\s*=\s*(?=\{)/.exec(html);
  return (at && questionWords(html.slice(at.index + at[0].length))) || UNREADABLE;
}

const UNREADABLE = 'A question was here, but it couldn’t be read.';

/** A tutor's question as text. It's answered where its card is. */
export function questionCard(words) {
  return el(
    'section',
    { class: 'viz viz-page', 'aria-label': 'Question' },
    el('div', { class: 'viz-words' }, (words || UNREADABLE).split(/\n{2,}/).map((text) => el('p', { text }))),
    words && el('p', { class: 'viz-note', text: 'Answer it in Trek on your computer or iPhone.' }),
  );
}

/** A page's card. `open`: it's still being written. */
export function pageCard(html, { open = false } = {}) {
  const words = !open && studyWords(html);
  if (words) return questionCard(words);
  const title = pageTitle(html);
  const head = (actions) =>
    el('div', { class: 'viz-head' }, el('span', { class: 'viz-kind' }, icon('page')), el('div', { class: `viz-title${title ? '' : ' unnamed'}`, text: title || 'Interactive page' }), actions);
  if (open) {
    return el('section', { class: 'viz viz-page', 'aria-label': 'Interactive page being written' }, head(el('span', { class: 'viz-drawing', text: 'Building…' })));
  }
  const id = `page-code-${++cards}`;
  const toggle = el('button', { type: 'button', class: 'viz-csv', 'aria-expanded': 'false', 'aria-controls': id }, 'Show code');
  const code = el('div', { class: 'viz-code', id, hidden: true });
  toggle.addEventListener('click', () => {
    const show = code.hidden;
    // Made the first time it's asked for: a page can be megabytes.
    if (show && !code.firstChild) {
      const copy = el('button', { type: 'button', class: 'viz-csv' }, icon('copy', 'viz-ico xs'), 'Copy');
      copy.addEventListener('click', () => copyText(html, 'Page source copied'));
      code.append(el('pre', { text: html.length > SHOWN ? `${html.slice(0, SHOWN)}\n…` : html, tabindex: '0' }), copy);
    }
    code.hidden = !show;
    toggle.textContent = show ? 'Hide code' : 'Show code';
    toggle.setAttribute('aria-expanded', String(show));
  });
  return el(
    'section',
    { class: 'viz viz-page', 'aria-label': `Interactive page${title ? `: ${title}` : ''}` },
    head(null),
    el('div', { class: 'viz-page-foot' }, el('p', { text: 'This page is interactive. Open the thread in Trek on your computer or iPhone to use it.' }), toggle),
    code,
  );
}

let cards = 0;
