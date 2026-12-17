// What a remote server asks before it does something, answered from the web remote: what's made of
// the form that came, and the card in a real browser against the demo computer (skipped where
// there's none).

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { CLICK_GUARD, answer, asking, buttons, complete, lasts, picksLasting, shown, suggested, takesClicks, tidied } from '../../../site/remote/js/server-words.js';
import { serve } from '../serve.mjs';
import { findChrome, openChrome } from './browser.mjs';

const choice = { key: 'ok', title: 'Allow?', required: true, kind: 'choice', choices: [{ value: 'once', title: 'Once' }, { value: 'always', title: 'Always', lasting: true }, { value: 'no', title: 'No', no: true }] };
const ask = (fields) => ({ request_id: 'r1', lasting: true, form: { from: 'Gmail', tool: 'trash_thread', label: 'trash thread', message: 'Bin it?', fields } });

test('a row says what is asked, and only a form it can show whole is shown', () => {
  const row = { id: 't', needs: { kind: 'question', text: 'Gmail asks before “trash thread”. Answer it on this PC.' }, server: ask([choice]) };
  assert.equal(tidied(row).needs.text, 'Gmail asks before “trash thread”');
  assert.equal(asking(row), row.server);
  const newer = { ...row, server: ask([choice, { key: 'x', title: 'Sign here', kind: 'signature' }]) };
  assert.equal(asking(newer), null);
  assert.equal(tidied(newer), newer, 'it still says where to answer');
  assert.equal(asking({ id: 't' }), null);
  assert.equal(tidied(undefined), undefined);
});

test('the notice gives its place to the card', () => {
  const notice = (text) => ({ kind: 'notice', text });
  const waits = notice('Gmail asks before “trash thread”. Answer it on this Mac.');
  const said = { kind: 'assistant', text: waits.text };
  const picked = notice('Gmail asked before “trash thread”: Once');
  assert.deepEqual(shown([said, waits], ask([choice])), [said]);
  assert.deepEqual(shown([said, waits], null), [said, waits]);
  assert.deepEqual(shown([notice('Gmail asked before “trash thread” on this Mac.'), picked], null), [picked]);
});

test('a choice the server keeps is never filled in, and only what was asked for goes', () => {
  assert.equal(buttons(ask([choice]).form), choice);
  const form = ask([
    { ...choice, default: 'always' },
    { key: 'n', title: 'Bunks', kind: 'number', default: 2 },
    { key: 'on', title: 'Quiet', required: true, kind: 'yes_no', default: false },
    { key: 'who', title: 'Who', kind: 'text' },
  ]).form;
  assert.equal(buttons(form), null);
  const begun = suggested(form);
  assert.deepEqual(begun, { n: 2, on: false });
  assert.equal(complete(form, begun), false);
  assert.equal(complete(form, { ...begun, ok: 'once' }), true, 'a no is an answer');
  assert.deepEqual(answer(form, { ok: 'once', n: ' 3 ', on: false, who: ' ', other: 'x' }), { ok: 'once', n: 3, on: false });
  assert.deepEqual(answer(form, { n: 'three' }), { n: 'three' }, 'the computer says what is wrong with it');
  assert.equal(picksLasting(form, { ok: 'always' }), true);
  assert.equal(picksLasting(form, { ok: 'once' }), false);
});

test('a yes that lasts is never filled in and is told apart', () => {
  const form = ask([
    { key: 'always', title: 'Always allow this tool', required: true, kind: 'yes_no', default: true, lasting: true },
    { key: 'quiet', title: 'Quiet', kind: 'yes_no', default: true },
  ]).form;
  assert.ok(lasts(form) && lasts(ask([choice]).form) && !lasts(ask([form.fields[1]]).form));
  assert.deepEqual(suggested(form), { quiet: true });
  assert.equal(complete(form, suggested(form)), false);
  assert.equal(complete(form, { always: false }), true);
  assert.equal(picksLasting(form, { always: true }), true);
  assert.equal(picksLasting(form, { always: false, quiet: true }), false);
});

test('a card that has just come up takes no click', () => {
  assert.equal(CLICK_GUARD, 400, 'as the computer has it');
  assert.equal(takesClicks(1000, 1399), false);
  assert.equal(takesClicks(1000, 1400), true);
});

const chrome = findChrome();

test('the card has the choices that came and sends one', { skip: !chrome && 'no Chrome here', timeout: 120_000 }, async (t) => {
  const port = 8743;
  const site = await serve(port);
  t.after(() => site.close());
  const page = await openChrome(chrome);
  t.after(() => page.close());
  const until = async (what, expression) => {
    for (let i = 0; i < 100; i += 1) {
      if (await page.run(expression).catch(() => false)) return;
      await new Promise((r) => setTimeout(r, 100));
    }
    assert.fail(`${what}: ${await page.run('document.body.innerText')}`);
  };
  const tap = (text) => page.run(`[...document.querySelectorAll('.card.server button')].find((b) => b.textContent.trim() === ${JSON.stringify(text)}).click()`);

  await page.go(`http://localhost:${port}/remote/iphone/`, 390, 'dark');
  await page.run(`location.assign('/remote/?demo')`);
  await until('the thread is listed', `document.body.innerText.includes('Gmail asks before “send message”')`);
  assert.ok(!(await page.run(`document.body.innerText.includes('this Mac')`)));
  // The second click of two lands on the card as it comes up, and answers nothing.
  await page.run(`new MutationObserver((_, watch) => {
    const yes = [...document.querySelectorAll('.card.server button')].find((b) => b.textContent.trim() === 'Allow once');
    if (yes) { watch.disconnect(); window.early = true; yes.click(); }
  }).observe(document.body, { childList: true, subtree: true })`);
  await page.run(`[...document.querySelectorAll('button')].find((b) => b.textContent.includes('Book the huts')).click()`);
  await until('the card', `!!document.querySelector('.card.server') && window.early`);
  await new Promise((r) => setTimeout(r, 600));
  assert.equal(await page.run(`!!document.querySelector('.card.server')`), true, 'still asking');
  assert.ok(!(await page.run(`document.body.innerText.includes('Gmail asked before')`)));

  // What the box doesn't show at once is said to be there.
  const hint = `document.querySelector('.card.server').innerText.includes('There’s more: scroll to read it all')`;
  const tall = (height) => page.run(`document.querySelector('.card.server pre.detail').style.maxHeight = '${height}px'`);
  await tall(2000);
  await until('all of it in view', `!${hint}`);
  await tall(40);
  await until('more to read', hint);
  assert.deepEqual(await page.run(`[...document.querySelectorAll('.card.server button')].map((b) => b.textContent.trim())`), ['Don’t allow', 'Always allow for these recipients', 'Allow once']);
  const words = await page.run(`document.querySelector('.card.server').innerText`);
  for (const said of ['maya@example.com', 'To: huts@example.com', 'is kept at Gmail, not in Trek']) assert.ok(words.includes(said), said);
  assert.equal(await page.run(`document.querySelectorAll('.card.server a').length`), 0, 'nothing in it is a link');

  // An "always" is asked about once more; a no leaves the card as it was.
  await page.run(`window.confirm = (text) => { window.asked = text; return false; }`);
  await tap('Always allow for these recipients');
  assert.match(await page.run('window.asked'), /Let Gmail do this without asking again/);
  assert.equal(await page.run(`!!document.querySelector('.card.server')`), true);
  await tap('Allow once');
  await until('answered', `document.body.innerText.includes('Gmail asked before “send message”: Allow once')`);
  assert.equal(await page.run(`!!document.querySelector('.card.server')`), false);
});
