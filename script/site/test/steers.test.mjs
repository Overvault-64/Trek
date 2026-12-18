// What was sent into a running turn and waits to be read, in the web remote: what it waits on, in
// the computer's words, and Send now. Drawn in a real browser; without one that part is left out.
//
//   node --test script/site/test/steers.test.mjs

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { ROOT, serve } from '../serve.mjs';
import { findChrome, openChrome } from './browser.mjs';
import { readNow } from '../../../site/remote/js/features/thread-extras.js';

test('Send now asks for the message by its text', () => {
  assert.deepEqual(readNow('t', { text: 'use the staging key', says: 'Waiting' }), { type: 'queue_action', thread_id: 't', index: 0, text: 'use the staging key', action: { kind: 'read_now' } });
});

const STEERS = [
  { text: '\nuse the staging key\nnot the live one', says: 'Waiting for gh run watch 4711 to finish', send_now: true },
  { text: 'and the docs', says: 'Read once you\'ve answered' },
  { text: '', images: 2, says: 'Read', read: true },
];

const DRAW = `(async () => {
  document.documentElement.innerHTML = '<head></head><body><div id="host"></div></body>';
  const { SteersStrip } = await import('/remote/js/features/thread-extras.js');
  const { html } = await import('/remote/js/ui.js');
  const { render } = await import('/remote/vendor/preact.mjs');
  const host = document.getElementById('host');
  render(html\`<\${SteersStrip} row=\${{ steers: ${JSON.stringify(STEERS)} }} threadId="t" />\`, host);
  const rows = [...host.querySelectorAll('.te-row')].map((r) => ['.te-row-title', '.te-row-sub', 'button'].map((s) => r.querySelector(s)?.textContent ?? null));
  render(html\`<\${SteersStrip} row=\${{}} threadId="t" />\`, host);
  return JSON.stringify({ rows, left: host.textContent });
})()`;

test('a message in the turn says what it waits on, and goes with its row', { timeout: 120_000 }, async (t) => {
  if (process.env.SITE_TEST_NO_BROWSER) return t.skip('SITE_TEST_NO_BROWSER is set');
  const path = findChrome();
  if (!path || typeof WebSocket !== 'function') return t.skip('no Chrome to draw in');
  const server = await serve(0, ROOT);
  let browser;
  try {
    browser = await openChrome(path);
    await browser.go(`http://127.0.0.1:${server.address().port}/remote/manifest.webmanifest`, 390, 'dark');
    const drawn = JSON.parse(await browser.run(DRAW));
    assert.deepEqual(drawn.rows, [
      ['use the staging key', 'Waiting for gh run watch 4711 to finish', 'Send now'],
      ['and the docs', "Read once you've answered", null],
      ['2 images', 'Read', null],
    ]);
    assert.equal(drawn.left, '');
  } finally {
    await browser?.close();
    server.close();
  }
});
