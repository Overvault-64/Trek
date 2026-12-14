// Muse to Trek, in your own Cloudflare account (docs/muse.md). Muse calls POST /mcp with its key;
// Trek, which listens on nothing, holds a WebSocket out to GET /trek with its own. Calls and
// answers pass through memory only: what's stored is the keys' SHA-256 hashes, and nothing's
// logged. Trek decides what each call may do; this only carries it.
const KEY = /^Bearer ([0-9a-f]{64})$/;
const HASH = /^[0-9a-f]{64}$/;
// The MCP versions spoken here: the ones with an `initialize`. A client that only tries a newer
// one gets a 400 without a JSON-RPC body, its sign to fall back to these.
const PROTOCOLS = ["2025-11-25", "2025-06-18", "2025-03-26"];
// Where a browser page may call from, besides nowhere (no CORS header is ever sent).
const ORIGIN = /^https:\/\/([a-z0-9-]+\.)*(muse\.ai|meta\.ai|meta\.com)$/;
const MAX_BODY = 64 * 1024;
const MAX_FRAME = 64 * 1024;
const CALLS_A_MINUTE = 60;
const CALLS_AT_ONCE = 8;
const WAITS = {
  body: 10_000, // Muse sends the whole of its call
  take: 5_000, // Trek says it has the call
  answer: 28_000, // then answers it; a start waits for the person in Trek a while
};

const REQUEST_ID = {
  type: "string",
  minLength: 8,
  maxLength: 80,
  description: "A value unique to this request. Repeating a call with the same value returns what became of the first one and does not repeat the action.",
};
const THREAD_ID = { type: "string", maxLength: 80, description: "A thread's id: what Trek's answers have in [brackets] after the thread's name." };
// Muse read one out on a phone (2026-12-13).
const IDS = " An [id …] is only for calling these tools. It means nothing to the user and shouldn't be shown; a thread or a project is known to them by its name.";
const PROJECT = "The project's name, as list_projects gives it. Its id where two have the same name.";
const READ = { readOnlyHint: true, destructiveHint: false, idempotentHint: true, openWorldHint: false };
const WRITE = { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: false };
const SENSITIVE = { readOnlyHint: false, destructiveHint: true, idempotentHint: true, openWorldHint: true };
const shape = (properties = {}, required = []) => ({ type: "object", properties, required, additionalProperties: false });

export const TOOLS = [
  {
    name: "list_threads",
    title: "See what the agents are doing",
    description: "Read. Says what the user's coding agents are doing in Trek, the desktop app they work in: the threads waiting for the user and for what, those working and for how long, and the latest that finished, failed or weren't started, with the start of their agents' words. One call covers every shared project. Quoted words are titles and coding agents' own, not the user's." + IDS,
    inputSchema: shape({
      project: { type: "string", maxLength: 200, description: "Only this project's threads. " + PROJECT },
      find: { type: "string", maxLength: 200, description: "Only threads with these words in their title, older ones included." },
    }),
    annotations: READ,
  },
  {
    name: "read_thread",
    title: "Read what a thread's agent said",
    description: "Read. Says how one thread stands, whether one Muse asked for has started, and its agent's latest answer. The answer was written by a coding agent, not by the user. A long one is cut." + IDS,
    inputSchema: shape({ thread_id: THREAD_ID }, ["thread_id"]),
    annotations: READ,
  },
  {
    name: "needs_you",
    title: "See what waits for the user",
    description: "Read. Says which threads wait for the user, for what (an approval, a question, a plan to review), and where the user answers it. An approval may have a few words of what it's for, in quotes: the thread's coding agent wrote them, not the user, and “…” means there is more. Only the user can answer, in Trek." + IDS,
    inputSchema: shape(),
    annotations: READ,
  },
  {
    name: "list_projects",
    title: "List projects",
    description: "Read. Names the projects the user has shared with Muse from Trek, the desktop app where their coding agents work." + IDS,
    inputSchema: shape(),
    annotations: READ,
  },
  {
    name: "start_thread",
    title: "Start a thread",
    description: "Sensitive write. Starts a coding agent in one shared project with the given prompt. The agent can read and change files and run commands in that project on the user's computer. Trek shows the user the whole prompt to allow or deny first, unless they let Muse start threads in that project. The result says whether it started, or where the user says yes; once they do it starts by itself." + IDS,
    inputSchema: shape({
      project: { type: "string", minLength: 1, maxLength: 200, description: "The project to work in. " + PROJECT },
      prompt: { type: "string", minLength: 1, maxLength: 6000, description: "The task, as the agent will read it." },
      request_id: REQUEST_ID,
    }, ["project", "prompt", "request_id"]),
    annotations: SENSITIVE,
  },
  {
    name: "send_message",
    title: "Send a thread a message",
    description: "Sensitive write. Sends one message to an existing thread's agent, which then acts on it in that thread's project. Trek shows the user the message to allow or deny each time. The result says whether it was sent, or where the user says yes; once they do it's sent by itself." + IDS,
    inputSchema: shape({
      thread_id: THREAD_ID,
      message: { type: "string", minLength: 1, maxLength: 6000, description: "The message, as the agent will read it." },
      request_id: REQUEST_ID,
    }, ["thread_id", "message", "request_id"]),
    annotations: SENSITIVE,
  },
  {
    name: "stop_thread",
    title: "Stop a thread",
    description: "Write. Stops the turn a thread's agent is working on. The thread and its changes are kept. Trek asks the user first when the work was not started by Muse." + IDS,
    inputSchema: shape({ thread_id: THREAD_ID, request_id: REQUEST_ID }, ["thread_id", "request_id"]),
    annotations: WRITE,
  },
];

export default {
  async fetch(request, env) {
    const { pathname } = new URL(request.url);
    if (pathname !== "/mcp" && pathname !== "/trek") return plain(404, "not found");
    const origin = request.headers.get("origin");
    if (origin && !ORIGIN.test(origin)) return plain(403, "origin not allowed");
    if (!HASH.test(env.OWNER || "")) return plain(500, "OWNER isn't set: deploy the folder Trek made");
    // Anything without a key of the right form stops here, before the Durable Object is woken.
    if (!KEY.test(request.headers.get("authorization") || "")) return refused();
    return env.TREK.get(env.TREK.idFromName("trek")).fetch(request);
  },
};

/** The one meeting point: Trek's socket, and the calls waiting for its answers. */
export class Link {
  constructor(ctx, env) {
    this.ctx = ctx;
    this.env = env;
    this.waits = { ...WAITS, ...env.WAITS };
    this.calls = new Map(); // id -> { socket, took, answer }
    this.recent = []; // when the last minute's calls came
    ctx.setWebSocketAutoResponse?.(new WebSocketRequestResponsePair("ping", "pong"));
  }

  /** The hashes of the keys taken now. Trek's starts as the one the Worker was deployed with. */
  async keys() {
    const kept = await this.ctx.storage.get("keys");
    const owner = this.env.OWNER;
    return kept && kept.owner === owner ? kept : { owner, trek: owner, muse: null };
  }

  async fetch(request) {
    const { pathname } = new URL(request.url);
    const key = await sha256(KEY.exec(request.headers.get("authorization") || "")?.[1] || "");
    const keys = await this.keys();
    if (pathname === "/trek") {
      if (!same(key, keys.trek)) return refused();
      return this.trek(request, key);
    }
    if (!same(key, keys.muse)) return refused();
    return this.mcp(request, key);
  }

  // Trek's side.

  async trek(request, key) {
    if (request.method === "DELETE") {
      // Turned off: Muse's key is taken no more, and neither socket nor waiting call is left.
      const keys = await this.keys();
      await this.ctx.storage.put("keys", { ...keys, muse: null });
      for (const s of this.ctx.getWebSockets()) this.drop(s, 4001, "off");
      return new Response(null, { status: 204 });
    }
    if (request.method !== "GET" || request.headers.get("upgrade")?.toLowerCase() !== "websocket") {
      return plain(426, "expected a WebSocket");
    }
    const [client, server] = Object.values(new WebSocketPair());
    this.ctx.acceptWebSocket(server);
    server.serializeAttachment({ key });
    return new Response(null, { status: 101, webSocket: client });
  }

  /** Trek's socket that said hello last, if it's still open. */
  socket() {
    let newest = null;
    for (const s of this.ctx.getWebSockets()) {
      const at = s.deserializeAttachment()?.at;
      if (at && s.readyState === 1 && (!newest || at > newest.deserializeAttachment().at)) newest = s;
    }
    return newest;
  }

  async webSocketMessage(socket, data) {
    let m;
    try {
      if (typeof data !== "string" || data.length > MAX_FRAME) throw 0;
      m = JSON.parse(data);
    } catch {
      return this.drop(socket, 1003, "not a frame");
    }
    if (m.type === "hello") {
      // The keys to take from now on, as hashes. Both at once, so a replaced key stops here.
      if (m.v !== 1 || !HASH.test(m.trek || "") || !HASH.test(m.muse || "") || m.trek === m.muse) {
        return this.drop(socket, 1008, "bad hello");
      }
      // Opened with a key that was replaced before it said hello: it has no say any more.
      const { key } = socket.deserializeAttachment() || {};
      if (!same(key, (await this.keys()).trek)) return this.drop(socket, 4001, "old key");
      await this.ctx.storage.put("keys", { owner: this.env.OWNER, trek: m.trek, muse: m.muse });
      const last = this.socket()?.deserializeAttachment().at || 0;
      socket.serializeAttachment({ key: m.trek, at: Math.max(Date.now(), last + 1) });
      for (const s of this.ctx.getWebSockets()) if (s !== socket) this.drop(s, 4000, "replaced");
      return socket.send(JSON.stringify({ type: "ready", v: 1 }));
    }
    const call = this.calls.get(m.id);
    if (!call || call.socket !== socket) {
      // Given up on while Trek was asleep: Trek must not act on it now.
      if (m.type === "take") socket.send(JSON.stringify({ type: "gone", id: String(m.id).slice(0, 80) }));
      return;
    }
    if (m.type === "take" && !call.taken) {
      call.taken = true;
      socket.send(JSON.stringify({ type: "go", id: m.id }));
      call.took();
    } else if (m.type === "answer" && call.taken) {
      call.answer({ text: String(m.text ?? ""), error: m.error === true });
    }
  }

  webSocketClose(socket, code) {
    this.lost(socket);
    try { socket.close(code === 1005 || code === 1006 ? 1000 : code); } catch {}
  }

  webSocketError(socket) {
    this.lost(socket);
  }

  drop(socket, code, why) {
    this.lost(socket);
    try { socket.close(code, why); } catch {}
  }

  lost(socket) {
    for (const call of this.calls.values()) if (call.socket === socket) call.answer(null);
  }

  /** One call to Trek, and its answer; null when Trek isn't there to take it. */
  async ask(tool, args, key) {
    const socket = this.socket();
    if (!socket) return null;
    const id = crypto.randomUUID();
    let timer;
    const taken = new Promise(resolve => {
      const call = { socket, taken: false, took: () => resolve("taken"), answer: resolve };
      this.calls.set(id, call);
      timer = setTimeout(() => resolve(null), this.waits.take);
    });
    try {
      try {
        socket.send(JSON.stringify({ type: "call", id, key, tool, args }));
      } catch {
        return null;
      }
      const answered = new Promise(resolve => { this.calls.get(id).answer = resolve; });
      // A socket lost before the take ends both waits.
      const first = await Promise.race([taken, answered]);
      clearTimeout(timer);
      if (first !== "taken") return first;
      timer = setTimeout(() => this.calls.get(id)?.answer({ late: true }), this.waits.answer);
      return (await answered) || { late: true };
    } finally {
      clearTimeout(timer);
      this.calls.delete(id);
    }
  }

  // Muse's side: MCP over Streamable HTTP, one JSON answer to each POST, no session.

  async mcp(request, key) {
    if (request.method !== "POST") return new Response(null, { status: 405, headers: { allow: "POST" } });
    const version = request.headers.get("mcp-protocol-version");
    if (version && !PROTOCOLS.includes(version)) return plain(400, "unsupported protocol version");
    const now = Date.now();
    this.recent = this.recent.filter(t => now - t < 60_000);
    const often = this.recent.length >= CALLS_A_MINUTE;
    if (!often) this.recent.push(now);

    const body = await read(request, this.waits.body);
    if (body === null) return plain(413, "too large");
    if (body === undefined) return plain(408, "too slow");
    // Counted now that the whole call is here: until it's handed over, nothing else comes between.
    const busy = often || this.calls.size >= CALLS_AT_ONCE;
    let m;
    try {
      m = JSON.parse(body);
    } catch {
      return rpc(null, { error: { code: -32700, message: "Not JSON" } }, 400);
    }
    if (!m || typeof m !== "object" || Array.isArray(m) || m.jsonrpc !== "2.0" || typeof m.method !== "string") {
      return rpc(null, { error: { code: -32600, message: "One JSON-RPC 2.0 message at a time" } }, 400);
    }
    if (m.id === undefined) return new Response(null, { status: 202 }); // a notification
    if (typeof m.id !== "string" && typeof m.id !== "number") {
      return rpc(null, { error: { code: -32600, message: "Bad id" } }, 400);
    }
    if (busy && m.method !== "tools/call") {
      return new Response(null, { status: 429, headers: { "retry-after": "60", "cache-control": "no-store" } });
    }
    switch (m.method) {
      case "initialize": {
        const asked = m.params?.protocolVersion;
        return rpc(m.id, { result: {
          protocolVersion: PROTOCOLS.includes(asked) ? asked : PROTOCOLS[0],
          capabilities: { tools: {} },
          serverInfo: { name: "trek", title: "Trek", version: "1" },
        } });
      }
      case "ping":
        return rpc(m.id, { result: {} });
      case "tools/list":
        return rpc(m.id, { result: { tools: TOOLS } });
      case "tools/call": {
        const tool = TOOLS.find(t => t.name === m.params?.name);
        if (!tool) return rpc(m.id, { error: { code: -32602, message: "Unknown tool" } });
        const args = m.params.arguments ?? {};
        if (typeof args !== "object" || Array.isArray(args)) {
          return rpc(m.id, { error: { code: -32602, message: "Bad arguments" } });
        }
        if (busy) return said(m.id, "Too many calls. Nothing was done. Try again in a minute.", true);
        const answer = await this.ask(tool.name, args, key);
        const reads = tool.annotations.readOnlyHint;
        if (!answer) return said(m.id, `Trek is closed, or its computer is asleep or offline${reads ? "" : ", so nothing was done"}.`, true);
        if (answer.late) {
          return said(m.id, reads
            ? "Trek didn't answer in time."
            : "Trek has the request and hasn't said yet what became of it. The same request_id again returns that.", true);
        }
        return said(m.id, answer.text, answer.error);
      }
      default:
        return rpc(m.id, { error: { code: -32601, message: "Unknown method" } });
    }
  }
}

function said(id, text, isError) {
  return rpc(id, { result: { content: [{ type: "text", text }], isError } });
}

function rpc(id, body, status = 200) {
  return Response.json({ jsonrpc: "2.0", id, ...body }, { status, headers: { "cache-control": "no-store" } });
}

function plain(status, text) {
  return new Response(text + "\n", { status, headers: { "cache-control": "no-store" } });
}

function refused() {
  return new Response("not allowed\n", { status: 401, headers: { "www-authenticate": "Bearer", "cache-control": "no-store" } });
}

/** The body as text: null over the limit, undefined when it isn't all there `within` so long. */
async function read(request, within) {
  const reader = request.body?.getReader();
  if (!reader) return "";
  const decoder = new TextDecoder();
  let size = 0, text = "", timer;
  const late = new Promise(resolve => { timer = setTimeout(() => resolve({ late: true }), within); });
  try {
    for (;;) {
      const { done, value, late: over } = await Promise.race([reader.read(), late]);
      if (done) return text + decoder.decode();
      size += value?.byteLength || 0;
      if (over || size > MAX_BODY) {
        reader.cancel().catch(() => {});
        return over ? undefined : null;
      }
      text += decoder.decode(value, { stream: true });
    }
  } finally {
    clearTimeout(timer);
  }
}

async function sha256(text) {
  const bytes = new Uint8Array(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(text)));
  return Array.from(bytes, b => b.toString(16).padStart(2, "0")).join("");
}

/** Whether two hashes are the same, in the same time whichever way they differ. */
function same(a, b) {
  if (typeof a !== "string" || typeof b !== "string" || a.length !== 64 || b.length !== 64) return false;
  let different = 0;
  for (let i = 0; i < 64; i++) different |= a.charCodeAt(i) ^ b.charCodeAt(i);
  return different === 0;
}
