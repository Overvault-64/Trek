// `quit` (quit.mjs) waits for a browser that's slow to go: the iPhone page's test failed in CI when
// its cleanup found Chrome still writing to its profile after the test had ended.
//
//   node script/site/test/run.mjs

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { existsSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { quit } from './quit.mjs';

// Writes to its folder all the time, and for another second once it's told to quit.
const SLOW = `
  const { mkdirSync, writeFileSync } = require('node:fs');
  const { join } = require('node:path');
  let n = 0;
  setInterval(() => {
    mkdirSync(join(process.argv[1], 'Default'), { recursive: true });
    for (let i = 0; i < 20; i++) writeFileSync(join(process.argv[1], 'Default', String(n++)), 'x');
    if (n === 20) console.log('writing');
  }, 0);
  process.on('SIGTERM', () => setTimeout(() => process.exit(0), 1000));
`;

test('a browser that writes to its profile as it quits leaves nothing behind', async () => {
  const profile = mkdtempSync(join(tmpdir(), 'trek-quit-test-'));
  const child = spawn(process.execPath, ['-e', SLOW, profile], { stdio: ['ignore', 'pipe', 'inherit'] });
  await once(child.stdout, 'data');
  await quit(child, profile);
  assert.ok(child.exitCode !== null || child.signalCode !== null, 'it has ended');
  assert.ok(!existsSync(profile), 'its folder is gone');
});

test('a browser that never started, or has ended, is no trouble', async () => {
  const none = mkdtempSync(join(tmpdir(), 'trek-quit-test-'));
  const never = spawn(join(none, 'no-such-browser'));
  never.on('error', () => {});
  await quit(never, none);
  assert.ok(!existsSync(none));
  const profile = mkdtempSync(join(tmpdir(), 'trek-quit-test-'));
  const ended = spawn(process.execPath, ['-e', '0']);
  await once(ended, 'exit');
  await quit(ended, profile);
  assert.ok(!existsSync(profile));
});
