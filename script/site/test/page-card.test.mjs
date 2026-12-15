// An interactive page in the web remote: a calm card that says where it runs, drawn in a real
// browser. Nothing of the page runs, loads or asks for anything here, its code is folded away,
// and a tutor's question never shows its answer. Headless Chrome; without one the drawing is
// left out.
//
//   node --test script/site/test/page-card.test.mjs

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { ROOT, serve } from '../serve.mjs';
import { findChrome, openChrome } from './browser.mjs';
import { pageTitle, studyWords } from '../../../site/remote/js/features/page-card.js';

const read = (path) => readFileSync(new URL(`../../../${path}`, import.meta.url), 'utf8');

test('a page is called by its title, else its first heading, as text', () => {
  assert.equal(pageTitle('<title>Desk &amp; clamp</title><h1>No</h1>'), 'Desk & clamp');
  assert.equal(pageTitle('<style>h1{}</style><h1 class="x">World &amp; the <em>Hunt</em></h1>'), 'World & the Hunt');
  assert.equal(pageTitle('<title></title><h2>From the heading</h2>'), 'From the heading');
  assert.equal(pageTitle('<h1>&#x2014; &#8212; &bogus; &#xd800;</h1>'), '— — &bogus; &#xd800;');
  assert.equal(pageTitle('<p>none</p>'), '');
  assert.ok([...pageTitle(`<title>${'word '.repeat(60)}</title>`)].length <= 80);
  const start = performance.now();
  pageTitle('<title '.repeat(200000));
  pageTitle(`${'<h1>'.repeat(50000)}`);
  assert.ok(performance.now() - start < 1500);
});

const question = (data) => read('crates/trek-core/src/study_card.html').replace('__DATA__', JSON.stringify(data));

test('a tutor’s question is read from its card, without its answer', () => {
  const card = question({ kind: 'check', prompt: 'Which is prime?', options: ['4', '5'], targets: [], answer: 'SECRET', explanation: 'SECRET', solution: 'SECRET' });
  assert.equal(studyWords(card), 'Which is prime?\n\nA. 4\n\nB. 5');
  assert.equal(studyWords('<p>DATA = {"prompt":"x"}</p>'), null, 'only Trek’s own card is one');
});

const HOSTILE = `<title>Orbit</title><img src="x" onerror="window.__ran=1"><script>window.__ran=1</script><iframe src="https://example.com/"></iframe><p>END OF PAGE</p>`;

const DRAW = (answer) => `(async () => {
  document.documentElement.innerHTML = '<head></head><body><div class="md" id="host"></div></body>';
  const { drawVisualizations } = await import('/remote/js/features/viz.js');
  const host = document.getElementById('host');
  const pre = (lang, text) => { const p = document.createElement('pre'), c = document.createElement('code'); c.className = 'language-' + lang; c.textContent = text; p.append(c); return p; };
  host.append(...${JSON.stringify(answer)}.map(([lang, text]) => pre(lang, text)));
  drawVisualizations(host, { live: false });
  const before = host.innerText;
  const shown = [...host.querySelectorAll('button')].find((b) => b.textContent === 'Show code');
  shown?.click();
  await new Promise((r) => setTimeout(r, 300));
  return JSON.stringify({ before, after: host.innerText, ran: !!window.__ran, live: host.querySelectorAll('iframe, script, img').length, pres: host.querySelectorAll('pre').length });
})()`;

test('a page shows as a card, runs nothing, and its code waits to be asked for', { timeout: 120_000 }, async (t) => {
  if (process.env.SITE_TEST_NO_BROWSER) return t.skip('SITE_TEST_NO_BROWSER is set');
  const path = findChrome();
  if (!path || typeof WebSocket !== 'function') return t.skip('no Chrome to draw in');
  const server = await serve(0, ROOT);
  let browser;
  try {
    browser = await openChrome(path);
    await browser.go(`http://127.0.0.1:${server.address().port}/remote/manifest.webmanifest`, 390, 'dark');
    const draw = async (answer) => JSON.parse(await browser.run(DRAW(answer)));
    const one = await draw([['trek-html', HOSTILE]]);
    assert.match(one.before, /Orbit/);
    assert.match(one.before, /on your computer or iPhone/);
    assert.ok(!one.before.includes('END OF PAGE'), 'its code is folded');
    assert.ok(one.after.includes('END OF PAGE'), 'and opens as text');
    assert.deepEqual([one.ran, one.live], [false, 0], 'as text alone');
    const asked = question({ kind: 'check', prompt: 'Which is prime?', options: ['4', '5'], targets: [], answer: 'SECRET' });
    for (const [lang, text] of [['trek-html', asked], ['trek-study', '{"prompt":"Which is prime?" "options":["4","5"],"answer":"SECRET"}'], ['Trek_Study', 'Which is prime?\nAnswer: SECRET']]) {
      const said = await draw([[lang, text]]);
      assert.match(said.before, /Which is prime\?/, lang);
      assert.ok(!said.after.includes('SECRET') && said.pres === 0, `${lang}: ${said.after}`);
    }
  } finally {
    await browser?.close();
    server.close();
  }
});
