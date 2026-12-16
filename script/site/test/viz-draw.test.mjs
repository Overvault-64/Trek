// Every `trek-viz` block draws in a real browser, whatever is wrong with it: the shared broken
// blocks and every slip (viz-slips.mjs), at a phone's width and a desktop's. A card has
// to show something, without falling back to its values, stay within its own width and not run on
// down the page. Headless Chrome, as in pictures.test.mjs; without one this is left out.
//
//   node --test script/site/test/viz-draw.test.mjs

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { ROOT, serve } from '../serve.mjs';
import { findChrome, openChrome } from './browser.mjs';
import { GOOD, common, slips } from './viz-slips.mjs';
import { read } from '../../../site/remote/js/features/viz-spec.js';

const broken = JSON.parse(readFileSync(new URL('../../../crates/trek-core/fixtures/viz-broken.json', import.meta.url)));

/** The different drawings the broken blocks come to, each with a block it came from. */
function drawings() {
  const seen = new Map();
  const add = (block) => {
    const drawn = read(block);
    const key = JSON.stringify(drawn);
    if (!seen.has(key)) seen.set(key, { block: block.slice(0, 300), says: /undefined|NaN|null|object/.test(block), ...drawn });
  };
  for (const { block } of broken) add(block);
  for (const [kind, body] of Object.entries(GOOD)) for (const slip of slips(common(kind, body))) add(slip);
  return [...seen.values()];
}

// Run in the page: the cards set up, each drawing drawn in turn, and what's wrong with any.
const SET_UP = `(async () => {
  document.documentElement.innerHTML = '<head><link rel="stylesheet" href="/remote/remote.css"><link rel="stylesheet" href="/remote/css/viz.css"></head><body><div id="host"></div></body>';
  document.documentElement.dataset.scheme = 'dark';
  await Promise.all([...document.querySelectorAll('link')].map((l) => new Promise((ok, no) => { l.onload = ok; l.onerror = no; })));
  const { card } = await import('/remote/js/features/viz-card.js');
  // One that's slow is drawn and timed once more before it counts: a busy machine stalls, and the
  // first of its kind waits for what it needs. One that's slow by itself is slow again.
  window.drawAll = (list, width, again = false) => {
    const late = [];
    const host = document.getElementById('host');
    host.style.width = width + 'px';
    const wrong = [];
    for (const drawing of list) {
      const { block, says, viz, notes, whole } = drawing;
      const start = performance.now();
      const node = card(viz, { width: width - 30, notes, whole, source: block });
      host.replaceChildren(node);
      const body = node.querySelector('.viz-body');
      const bad = [];
      const look = (view) => {
        const { height } = node.getBoundingClientRect();
        if (node.hasAttribute('data-listed')) bad.push(view + ' fell back to its values');
        if (body.getBoundingClientRect().height < 30 && viz.text !== '') bad.push(view + ' drew nothing');
        if (height > 5000) bad.push(view + ' is ' + height + ' px tall');
        if (node.scrollWidth > node.clientWidth + 3) bad.push(view + ' runs ' + (node.scrollWidth - node.clientWidth) + ' px past its edge');
        if (!says && /undefined|NaN|\\[object|null/.test(body.textContent)) bad.push(view + ' says ' + /\\S*(undefined|NaN|\\[object|null)\\S*/.exec(body.textContent)[0]);
      };
      look('the picture');
      body.querySelector('[data-pick], [data-line]')?.dispatchEvent(new MouseEvent('click', { bubbles: true, clientX: 60 }));
      look('a mark picked');
      const data = node.querySelector('[data-view=data]');
      if (data) { data.click(); look('its data'); }
      const took = performance.now() - start;
      if (took > 1000) { if (again) bad.push('took ' + Math.round(took) + ' ms twice over'); else late.push(drawing); }
      if (bad.length) wrong.push(bad.join('; ') + ' at ' + width + ' px: ' + block);
    }
    return late.length ? [...wrong, ...drawAll(late, width, true)] : wrong;
  };
})()`;

test('every broken block draws in a browser, at a phone’s width and a desktop’s', { timeout: 600_000 }, async (t) => {
  if (process.env.SITE_TEST_NO_BROWSER) return t.skip('SITE_TEST_NO_BROWSER is set');
  const path = findChrome();
  if (!path || typeof WebSocket !== 'function') return t.skip('no Chrome to draw in');
  const list = drawings();
  assert.ok(list.length > 5000, `${list.length} different drawings`);
  const server = await serve(0, ROOT);
  let browser;
  try {
    browser = await openChrome(path);
    for (const width of [320, 760]) {
      await browser.go(`http://127.0.0.1:${server.address().port}/remote/manifest.webmanifest`, width, 'dark');
      await browser.run(SET_UP);
      // The first card of a page waits for the fonts and the styles, seconds on a busy machine:
      // it's drawn once before any is timed.
      await browser.run(`drawAll(${JSON.stringify(list.slice(0, 1))}, ${width})`, 60_000);
      const wrong = [];
      for (let i = 0; i < list.length; i += 100) {
        wrong.push(...(await browser.run(`drawAll(${JSON.stringify(list.slice(i, i + 100))}, ${width})`, 60_000)));
      }
      assert.deepEqual(wrong.slice(0, 20), [], `${wrong.length} of ${list.length} drawings`);
    }
    t.diagnostic(`${list.length} different drawings, at two widths`);
  } finally {
    await browser?.close();
    server.close();
  }
});
