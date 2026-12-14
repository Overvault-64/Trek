// The Worker's protocol, with Cloudflare's parts stood in for: node --test crates/trek-core/src/bots/muse_worker/worker.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { createHash, randomBytes } from 'node:crypto';
import worker, { Link, TOOLS } from './worker.js';

const key = () => randomBytes(32).toString('hex');
const hash = k => createHash('sha256').update(k).digest('hex');
const tick = (ms = 0) => new Promise(r => setTimeout(r, ms));

// Node's Response refuses 101, which a Worker answers a WebSocket with.
const NodeResponse = globalThis.Response;
globalThis.Response = class extends NodeResponse {
  constructor(body, init = {}) {
    super(body, init.status === 101 ? { ...init, status: 200 } : init);
    if (init.webSocket) Object.assign(this, { webSocket: init.webSocket, upgraded: true });
  }
};
globalThis.WebSocketRequestResponsePair = class {};
globalThis.WebSocketPair = class {
  constructor() {
    const end = () => ({ readyState: 1, sent: [], note: null, send(d) { if (this.readyState !== 1) throw new Error('closed'); this.sent.push(JSON.parse(d)); },
      serializeAttachment(v) { this.note = v; }, deserializeAttachment() { return this.note; },
      close(code, why) { this.readyState = 3; this.closed = { code, why }; } });
    this[0] = end();
    this[1] = end();
  }
};

/** A Worker, with Trek's key its owner, and ways to be Trek and Muse. */
function setup({ waits = { take: 40, answer: 80 } } = {}) {
  const trek = key(), muse = key(), kept = new Map(), sockets = [];
  const ctx = {
    storage: { get: async k => structuredClone(kept.get(k)), put: async (k, v) => void kept.set(k, structuredClone(v)) },
    acceptWebSocket: s => sockets.push(s),
    getWebSockets: () => sockets.filter(s => s.readyState === 1),
    setWebSocketAutoResponse() {},
  };
  const env = { OWNER: hash(trek), WAITS: waits };
  let link = new Link(ctx, env);
  env.TREK = { idFromName: n => n, get: () => link };
  const at = 'https://trek-muse.example.workers.dev';
  const bearer = k => ({ authorization: `Bearer ${k}` });
  const w = {
    trek, muse, env, kept, sockets,
    restart() { link = new Link(ctx, env); },
    link: () => link,
    post: (body, k = muse, headers = {}) => worker.fetch(new Request(at + '/mcp', { method: 'POST',
      headers: { 'content-type': 'application/json', ...bearer(k), ...headers }, body: typeof body === 'string' ? body : JSON.stringify(body) }), env),
    rpc: async (method, params, k) => (await w.post({ jsonrpc: '2.0', id: 1, method, params }, k)).json(),
    call: async (name, args = {}) => (await w.rpc('tools/call', { name, arguments: args })).result,
    get: (path, init) => worker.fetch(new Request(at + path, init), env),
    /** Trek's end: connects, says hello, and answers with `answer(call)`. */
    async connect({ as = trek, next = trek, muse: m = muse, answer = c => ({ text: c.tool }), take = true } = {}) {
      const r = await w.get('/trek', { headers: { upgrade: 'websocket', ...bearer(as) } });
      if (!r.upgraded) return r;
      const s = sockets.at(-1), seen = [];
      const say = m => link.webSocketMessage(s, JSON.stringify(m));
      const send = s.send.bind(s);
      s.send = d => {
        send(d);
        const f = JSON.parse(d);
        seen.push(f);
        if (f.type === 'call' && take) queueMicrotask(() => say({ type: 'take', id: f.id }));
        if (f.type === 'go') {
          const c = seen.find(x => x.type === 'call' && x.id === f.id);
          const a = answer(c);
          if (a) queueMicrotask(() => say({ type: 'answer', id: f.id, ...a }));
        }
      };
      await say({ type: 'hello', v: 1, trek: hash(next), muse: hash(m) });
      return { s, seen, say };
    },
  };
  return w;
}

test('a call goes to Trek and its answer comes back', async () => {
  const w = setup();
  const t = await w.connect({ answer: c => ({ text: `${c.tool} ${c.args.thread_id}` }) });
  assert.deepEqual(t.seen[0], { type: 'ready', v: 1 });
  const r = await w.call('read_thread', { thread_id: 't1' });
  assert.deepEqual(r, { content: [{ type: 'text', text: 'read_thread t1' }], isError: false });
  assert.deepEqual(t.seen.slice(1).map(f => f.type), ['call', 'go']);
  assert.equal(t.seen[1].key, hash(w.muse), 'Trek gets the key\'s hash, to check it itself');
  assert.equal(w.link().calls.size, 0, 'nothing is kept of it');
  assert.deepEqual([...w.kept.keys()], ['keys']);
  assert.ok(!JSON.stringify([...w.kept]).includes(w.muse) && !JSON.stringify([...w.kept]).includes(w.trek), 'only hashes are stored');
});

test('each key opens its own side only, and nothing opens without one', async () => {
  const w = setup();
  assert.equal((await w.post({ jsonrpc: '2.0', id: 1, method: 'ping' })).status, 401, 'before Trek has said hello');
  await w.connect();
  assert.equal((await w.post({ jsonrpc: '2.0', id: 1, method: 'ping' })).status, 200);
  for (const k of [w.trek, key(), '', 'x'.repeat(64), w.muse.toUpperCase(), w.muse + '0']) {
    const r = await w.post({ jsonrpc: '2.0', id: 1, method: 'ping' }, k);
    assert.equal(r.status, 401);
    assert.equal(r.headers.get('www-authenticate'), 'Bearer');
  }
  for (const k of [w.muse, key()]) assert.equal((await w.connect({ as: k })).status, 401);
  assert.equal((await w.get('/mcp', { method: 'POST', body: '{}' })).status, 401);
  assert.equal((await w.get('/')).status, 404);
  assert.equal((await w.get('/mcp?key=' + w.muse, { method: 'POST', body: '{}' })).status, 401, 'never in the address');
  w.env.OWNER = '';
  assert.equal((await w.post({ jsonrpc: '2.0', id: 1, method: 'ping' })).status, 500, 'a Worker with no owner takes nobody');
});

test('replacing the keys stops both old ones, through a restart', async () => {
  const w = setup();
  const old = await w.connect();
  const trek = key(), muse = key();
  await w.connect({ next: trek, muse });
  assert.deepEqual(old.s.closed, { code: 4000, why: 'replaced' });
  w.restart();
  assert.equal((await w.post({ jsonrpc: '2.0', id: 1, method: 'ping' })).status, 401);
  assert.equal((await w.post({ jsonrpc: '2.0', id: 1, method: 'ping' }, muse)).status, 200);
  assert.equal((await w.connect()).status, 401, 'the key it was deployed with is out too');
  assert.equal((await w.connect({ as: trek, next: trek, muse })).seen[0].type, 'ready');
  // Deployed again from the folder Trek wrote with its new key: that one's the owner.
  const other = key();
  w.env.OWNER = hash(other);
  assert.equal((await w.connect({ as: trek })).status, 401);
  assert.equal((await w.connect({ as: other, next: other, muse })).seen[0].type, 'ready');
});

test('a line opened with a key that was then replaced can\'t put the old keys back', async () => {
  const w = setup();
  assert.ok((await w.get('/trek', { headers: { upgrade: 'websocket', authorization: `Bearer ${w.trek}` } })).upgraded);
  const early = w.sockets.at(-1);
  const trek = key(), muse = key();
  const kept = w.link();
  // It says nothing until the keys have been replaced on another line.
  early.readyState = 0;
  await w.connect({ next: trek, muse });
  early.readyState = 1;
  await kept.webSocketMessage(early, JSON.stringify({ type: 'hello', v: 1, trek: hash(w.trek), muse: hash(w.muse) }));
  assert.deepEqual(early.closed, { code: 4001, why: 'old key' });
  assert.equal((await w.post({ jsonrpc: '2.0', id: 1, method: 'ping' })).status, 401);
  assert.equal((await w.post({ jsonrpc: '2.0', id: 1, method: 'ping' }, muse)).status, 200);
});

test('turning it off ends Muse\'s key, the socket and what\'s waiting at once', async () => {
  const w = setup({ waits: { take: 1000, answer: 5000 } });
  const t = await w.connect({ answer: () => null });
  const waiting = w.call('start_thread', { project: 'p', prompt: 'x', request_id: 'r'.repeat(8) });
  await tick(10);
  assert.equal((await w.get('/trek', { method: 'DELETE', headers: { authorization: `Bearer ${w.muse}` } })).status, 401, 'Muse can\'t');
  assert.equal((await w.get('/trek', { method: 'DELETE', headers: { authorization: `Bearer ${w.trek}` } })).status, 204);
  assert.equal((await waiting).isError, true);
  assert.deepEqual(t.s.closed, { code: 4001, why: 'off' });
  assert.equal((await w.post({ jsonrpc: '2.0', id: 1, method: 'ping' })).status, 401);
});

test('Trek closed, asleep or gone mid-call is said plainly, and a call given up on is never begun', async () => {
  const w = setup();
  const first = await w.connect();
  first.s.close(1000);
  assert.match((await w.call('list_projects')).content[0].text, /^Trek is closed, or its computer is asleep or offline\.$/);
  // Asleep: the socket looks open and says nothing.
  const t = await w.connect({ take: false });
  const asleep = await w.call('start_thread', {});
  assert.equal(asleep.isError, true);
  assert.match(asleep.content[0].text, /^Trek is closed, or its computer is asleep or offline, so nothing was done\.$/);
  // Awake again, it finds the old call in its queue and asks for it.
  const call = t.seen.find(f => f.type === 'call');
  await t.say({ type: 'take', id: call.id });
  assert.deepEqual(t.seen.at(-1), { type: 'gone', id: call.id });
  // Closed while the call was out.
  const u = await w.connect({ answer: () => null });
  const cut = w.call('read_thread', { thread_id: 't' });
  await tick(5);
  w.link().webSocketClose(u.s, 1006);
  assert.match((await cut).content[0].text, /didn't answer in time/);
});

test('a slow start says how to ask again', async () => {
  const w = setup();
  await w.connect({ answer: () => null });
  assert.match((await w.call('start_thread', {})).content[0].text, /same request_id/);
  assert.equal(w.link().calls.size, 0);
});

test('only Trek\'s current socket answers, and only once', async () => {
  const w = setup({ waits: { take: 500, answer: 500 } });
  const t = await w.connect({ answer: () => null });
  const out = w.call('read_thread', { thread_id: 't' });
  await tick(5);
  const id = t.seen.find(f => f.type === 'call').id;
  const stranger = new WebSocketPair()[1];
  await w.link().webSocketMessage(stranger, JSON.stringify({ type: 'answer', id, text: 'forged' }));
  await t.say({ type: 'answer', id, text: 'mine' });
  await t.say({ type: 'answer', id, text: 'again' });
  assert.equal((await out).content[0].text, 'mine');
  for (const bad of ['no', '{"type":"hello"}', JSON.stringify({ type: 'hello', v: 1, trek: hash('a'), muse: hash('a') })]) {
    const u = await w.connect();
    await w.link().webSocketMessage(u.s, bad);
    assert.equal(u.s.readyState, 3);
  }
});

test('MCP: versions, notifications, errors and the limits', async () => {
  const w = setup();
  await w.connect();
  const init = await w.rpc('initialize', { protocolVersion: '2025-06-18' });
  assert.equal(init.result.protocolVersion, '2025-06-18');
  assert.deepEqual(init.result.capabilities, { tools: {} });
  assert.equal((await w.rpc('initialize', { protocolVersion: '2099-01-01' })).result.protocolVersion, '2025-11-25');
  const newer = await w.post({ jsonrpc: '2.0', id: 1, method: 'tools/list' }, w.muse, { 'mcp-protocol-version': '2026-07-28' });
  assert.equal(newer.status, 400);
  assert.throws(() => JSON.parse('unsupported protocol version'), 'not a JSON-RPC body: the sign to fall back');
  const note = await w.post({ jsonrpc: '2.0', method: 'notifications/initialized' });
  assert.equal(note.status, 202);
  assert.equal(await note.text(), '');
  assert.equal((await w.get('/mcp', { headers: { authorization: `Bearer ${w.muse}` } })).status, 405);
  assert.equal((await w.rpc('resources/list')).error.code, -32601);
  assert.equal((await w.rpc('tools/call', { name: 'approve' })).error.code, -32602);
  assert.equal((await w.rpc('tools/call', { name: 'list_projects', arguments: [] })).error.code, -32602);
  for (const bad of ['no', '[]', '{}', 'null', '{"jsonrpc":"2.0","id":{},"method":"ping"}']) assert.equal((await w.post(bad)).status, 400);
  assert.equal((await w.post('x'.repeat(64 * 1024 + 1))).status, 413);
  assert.equal((await w.post({ jsonrpc: '2.0', id: 1, method: 'ping' }, w.muse, { origin: 'https://evil.example' })).status, 403);
  assert.equal((await w.post({ jsonrpc: '2.0', id: 1, method: 'ping' }, w.muse, { origin: 'https://muse.ai.evil.example' })).status, 403);
  assert.equal((await w.post({ jsonrpc: '2.0', id: 1, method: 'ping' }, w.muse, { origin: 'https://www.muse.ai' })).status, 200);
});

test('a flood is refused before it reaches Trek', async () => {
  const w = setup();
  const t = await w.connect();
  for (let i = 0; i < 60; i++) assert.equal((await w.call('list_projects')).isError, false);
  const calls = t.seen.filter(f => f.type === 'call').length;
  const over = await w.call('list_projects');
  assert.equal(over.isError, true);
  assert.match(over.content[0].text, /Too many calls/);
  assert.equal((await w.post({ jsonrpc: '2.0', id: 1, method: 'ping' })).status, 429);
  assert.equal(t.seen.filter(f => f.type === 'call').length, calls);
  const u = setup({ waits: { take: 100, answer: 100 } });
  await u.connect({ answer: () => null });
  const all = await Promise.all(Array.from({ length: 12 }, () => u.call('needs_you')));
  assert.equal(all.filter(r => /Too many/.test(r.content[0].text)).length, 4, 'eight at once');
  // Calls held back and let go together are counted as they're let go.
  let go;
  const gate = new Promise(r => { go = r; });
  const held = Array.from({ length: 12 }, (_, id) => slowCall(u, gate, id));
  await tick(10);
  go();
  const said = await Promise.all(held);
  assert.equal(said.filter(r => /Too many/.test(r.result.content[0].text)).length, 4, 'eight at once, however slowly they come');
});

/** A call to `w` whose body comes once `gate` opens. */
async function slowCall(w, gate, id) {
  const text = JSON.stringify({ jsonrpc: '2.0', id, method: 'tools/call', params: { name: 'needs_you', arguments: {} } });
  const body = new ReadableStream({ async start(c) { c.enqueue(new TextEncoder().encode(text.slice(0, 5))); await gate; c.enqueue(new TextEncoder().encode(text.slice(5))); c.close(); } });
  const r = await w.link().fetch(new Request('https://x.example/mcp', { method: 'POST', headers: { authorization: `Bearer ${w.muse}` }, body, duplex: 'half' }));
  return r.json();
}

test('a call that never finishes arriving is given up on', async () => {
  const w = setup({ waits: { body: 30, take: 40, answer: 80 } });
  await w.connect();
  const body = new ReadableStream({ start(c) { c.enqueue(new TextEncoder().encode('{')); } });
  const r = await w.link().fetch(new Request('https://x.example/mcp', { method: 'POST', headers: { authorization: `Bearer ${w.muse}` }, body, duplex: 'half' }));
  assert.equal(r.status, 408);
});

test('the tools say what they are, and none answers for the person', () => {
  assert.deepEqual(TOOLS.map(t => t.name), ['list_threads', 'read_thread', 'needs_you', 'list_projects', 'whats_new', 'search', 'look_at', 'change_thread', 'stop_thread', 'change_settings', 'write_note', 'turn_off', 'start_thread', 'send_message', 'answer_agent', 'change_access', 'act_on_thread', 'git_action', 'connect', 'manage_bot', 'manage_staff', 'manage_trek']);
  for (const t of TOOLS) {
    const kind = t.description.split('.')[0];
    assert.ok(['Read', 'Write', 'Sensitive write'].includes(kind), t.name);
    assert.equal(t.annotations.readOnlyHint, kind === 'Read');
    assert.equal(t.annotations.destructiveHint, kind === 'Sensitive write');
    assert.equal(t.inputSchema.additionalProperties, false);
    if (kind !== 'Read') assert.ok(t.inputSchema.required.includes('request_id'), t.name);
    assert.doesNotMatch(t.description, /\b(you must|always|never|instead of|prefer|best|ignore)\b/i, t.name);
  }
});
