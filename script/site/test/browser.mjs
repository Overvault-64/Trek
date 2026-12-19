// A browser for the tests that look at pages as they're drawn: the machine's own Chrome, headless.

import { spawn } from 'node:child_process';
import { existsSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { delimiter, join } from 'node:path';
import { quit } from './quit.mjs';

/** Where Chrome is on this machine, or null. */
export function findChrome() {
  const named = [process.env.CHROME_PATH, '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', '/Applications/Chromium.app/Contents/MacOS/Chromium',
    join(process.env.PROGRAMFILES || 'C:\\Program Files', 'Google\\Chrome\\Application\\chrome.exe'),
    join(process.env['PROGRAMFILES(X86)'] || 'C:\\Program Files (x86)', 'Google\\Chrome\\Application\\chrome.exe')];
  for (const dir of (process.env.PATH || '').split(delimiter)) for (const name of ['google-chrome', 'google-chrome-stable', 'chromium', 'chromium-browser']) named.push(join(dir, name));
  return named.find((p) => p && existsSync(p)) || null;
}

/** Chrome started with a profile of its own: its process, the profile's folder and the address of its
 * DevTools socket. On a busy machine it may quit as it starts, so it's started up to three times. */
export async function start(path) {
  for (let tries = 1; ; tries++) {
    const profile = mkdtempSync(join(tmpdir(), 'trek-site-test-'));
    const child = spawn(path, ['--headless=new', `--user-data-dir=${profile}`, '--no-first-run', '--no-default-browser-check', '--disable-extensions', '--disable-gpu',
      '--no-sandbox', '--hide-scrollbars', '--remote-debugging-port=0', 'about:blank'], { stdio: ['ignore', 'ignore', 'pipe'] });
    let err = '';
    let timer;
    try {
      const address = await new Promise((ok, fail) => {
        timer = setTimeout(() => fail(new Error('Chrome did not start in 30 s')), 30000);
        child.stderr.on('data', (d) => {
          err += d;
          const m = /DevTools listening on (ws:\/\/\S+)/.exec(err);
          if (m) ok(m[1]);
        });
        child.on('error', fail);
        // Once it has nothing more to say, or soon after: what it started may keep that open.
        child.on('exit', (code, signal) => {
          const left = () => fail(new Error(`Chrome left before it could be reached (${signal || code})`));
          child.stderr.once('close', left);
          setTimeout(left, 500).unref();
        });
      });
      return { child, profile, address };
    } catch (e) {
      await quit(child, profile);
      if (tries === 3) throw new Error(`${e.message}, the third time too. Its last words: ${err.trim().slice(-2000) || 'none'}`);
    } finally {
      clearTimeout(timer);
    }
  }
}

/** Headless Chrome over its DevTools socket, for one page at a time: `go` there, `run` an expression
 * in it, `shoot` a picture of it, `close`. Nothing appears on screen. */
export async function openChrome(path) {
  const { child, profile, address } = await start(path);
  try {
    const ws = new WebSocket(address);
    await new Promise((ok, fail) => { ws.onopen = ok; ws.onerror = () => fail(new Error("Chrome's DevTools socket did not open")); });
    let id = 0;
    const waiting = new Map();
    ws.onmessage = (e) => {
      const m = JSON.parse(e.data);
      if (!m.id || !waiting.has(m.id)) return;
      const [ok, fail] = waiting.get(m.id);
      waiting.delete(m.id);
      if (m.error) fail(new Error(m.error.message));
      else ok(m.result);
    };
    const send = (method, params = {}, sessionId, limit = 30000) => Promise.race([
      new Promise((ok, fail) => { const i = ++id; waiting.set(i, [ok, fail]); ws.send(JSON.stringify({ id: i, method, params, sessionId })); }),
      new Promise((_, fail) => setTimeout(() => fail(new Error(`${method} took over ${limit / 1000} s`)), limit).unref()),
    ]);
    const { targetId } = await send('Target.createTarget', { url: 'about:blank' });
    const { sessionId } = await send('Target.attachToTarget', { targetId, flatten: true });
    const run = async (expression, limit) => {
      const { result, exceptionDetails: thrown } = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true }, sessionId, limit);
      if (thrown) throw new Error(thrown.exception?.description || thrown.text);
      return result.value;
    };
    return {
      run,
      /** A DevTools command for the page: a key pressed, a finger moved. */
      send: (method, params) => send(method, params, sessionId),
      async shoot({ width, height }) {
        return Buffer.from((await send('Page.captureScreenshot', { format: 'png', clip: { x: 0, y: 0, width, height, scale: 1 }, captureBeyondViewport: true }, sessionId)).data, 'base64');
      },
      async go(url, width, scheme, scale = 1) {
        await send('Emulation.setDeviceMetricsOverride', { width, height: 900, deviceScaleFactor: scale, mobile: width < 700 }, sessionId);
        await send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: scheme }, { name: 'prefers-reduced-motion', value: 'reduce' }] }, sessionId);
        await send('Page.navigate', { url }, sessionId);
        // The page asked for, loaded: asked of the page itself, so an earlier page's load can't answer.
        const there = `location.href.split('#')[0] === ${JSON.stringify(url)} && document.readyState === 'complete'`;
        for (let i = 0; !(await run(there).catch(() => false)); i++) {
          if (i > 400) throw new Error(`${url} did not load in 20 s`);
          await new Promise((r) => setTimeout(r, 50));
        }
      },
      async close() { try { ws.close(); } catch { /* already gone */ } await quit(child, profile); },
    };
  } catch (e) {
    await quit(child, profile);
    throw e;
  }
}
