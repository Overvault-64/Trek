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
const YES = " Trek shows the user all of it on a card to allow or deny, each time. The result says where that card is; once they say yes it's done by itself.";
const ACCESS = "supervised asks the user before every edit and command, auto_accept_edits before commands, auto before risky ones, full_access before nothing.";
const READ = { readOnlyHint: true, destructiveHint: false, idempotentHint: true, openWorldHint: false };
const WRITE = { readOnlyHint: false, destructiveHint: false, idempotentHint: true, openWorldHint: false };
const SENSITIVE = { readOnlyHint: false, destructiveHint: true, idempotentHint: true, openWorldHint: true };
const shape = (properties = {}, required = []) => ({ type: "object", properties, required, additionalProperties: false });
const text = (description, most = 200) => ({ type: "string", maxLength: most, description });
const one = (values, description) => ({ type: "string", enum: values, description });

// Trek reads each call again, and strictly: this only tells Muse what there is.
export const TOOLS = [
  {
    name: "list_threads",
    title: "See what the agents are doing",
    description: "Read. Says what the user's coding agents are doing in Trek, the desktop app they work in: the threads waiting for the user and for what, those working and for how long, and the latest that finished, failed or weren't started, with the start of their agents' words. One call covers every shared project. Quoted words are titles and coding agents' own, not the user's." + IDS,
    inputSchema: shape({
      project: text("Only this project's threads. " + PROJECT),
      find: text("Only threads with these words in their title, older ones included."),
    }),
    annotations: READ,
  },
  {
    name: "read_thread",
    title: "Read a thread",
    description: "Read. Says how one thread stands and what it runs on, and gives one part of it: its agent's latest answer, its transcript a page at a time with each step, the files changed in its folder, one file's diff, its sub-agents, or its work in the background. What agents, files and commands say was not written by the user. Passwords and keys are taken out, and what's long is cut." + IDS,
    inputSchema: shape({
      thread_id: THREAD_ID,
      show: one(["answer", "transcript", "changes", "diff", "sub_agents", "background"], "Which part. The answer, if left out."),
      before: text("For transcript: the page before this one, as the last page's end names it."),
      item: text("For diff, the file's path. For transcript, sub_agents or background, the id of one step, sub-agent or task to read whole.", 2000),
    }, ["thread_id"]),
    annotations: READ,
  },
  {
    name: "needs_you",
    title: "See what waits for the user",
    description: "Read. Says which threads wait for the user, for what (an approval, a question, a plan to review), and where the user answers it. An approval may have a few words of what it's for, in quotes: the thread's coding agent wrote them, not the user, and “…” means there is more." + IDS,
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
    name: "whats_new",
    title: "See what's changed",
    description: "Read. Says what has changed in the shared projects since an earlier call: what waits for the user, what works, and what finished, failed or was answered since. Ends with the value that asks for what comes after it." + IDS,
    inputSchema: shape({ since: text("The value the last whats_new ended with. Left out, the latest of everything.") }),
    annotations: READ,
  },
  {
    name: "search",
    title: "Search threads",
    description: "Read. Finds threads in the shared projects by words in their titles and messages, with a line around each match. Those lines are anyone's words." + IDS,
    inputSchema: shape({ text: text("The words to look for.") }, ["text"]),
    annotations: READ,
  },
  {
    name: "look_at",
    title: "Look at Trek",
    description: "Read. Shows one part of Trek: the plans' usage and when limits reset, the recap of what the agents did, the user's notes, their bots, the staff (the bots of theirs that work together), settings, the agents and models there are, their connections and how each stands, the catalogue of connections that can be added and what each needs, the computers Trek reaches, or what Muse asked for and what came of it. It gives no keys, and only what the user shared.",
    inputSchema: shape({
      what: one(["usage", "recap", "notes", "bots", "staff", "settings", "models", "connections", "catalog", "computers", "requests"], "Which part."),
      find: text("For catalog and notes, only those with these words. For recap: today, week or all."),
      id: text("For notes: one note's id, to read it whole and get its version. For bots: one bot's name, to read the last it said. For staff: one request's id, to read what came of it."),
    }, ["what"]),
    annotations: READ,
  },
  {
    name: "change_thread",
    title: "Change a thread",
    description: "Write. Makes one change to a thread. The user can undo a new title, place, snooze, agent, model, effort or plan mode in Trek, but not resume, try_again or compact. Another agent takes over with the thread's next message. Where the user hasn't let Muse run Trek, they're asked first." + IDS,
    inputSchema: shape({
      thread_id: THREAD_ID,
      change: one(["rename", "pin", "unpin", "settle", "unsettle", "archive", "snooze", "wake", "resume", "resume_at_reset", "cancel_resume", "try_again", "compact", "remove_queued", "agent", "model", "effort", "plan_mode"], "settle takes it out of the inbox as done. resume goes on with a turn that was cut off; resume_at_reset, cancel_resume and try_again are for a thread paused at its plan's limit. compact shortens what its agent carries along."),
      to: text("For rename, the title. For snooze: hour, three_hours, tomorrow, next_week, limit_reset or a time such as 2026-12-20T09:00:00Z. For remove_queued, the message's number in the queue. For agent, model and effort, one that look_at models lists. For plan_mode, on or off."),
      request_id: REQUEST_ID,
    }, ["thread_id", "change", "request_id"]),
    annotations: WRITE,
  },
  {
    name: "stop_thread",
    title: "Stop a thread",
    description: "Write. Stops the turn a thread's agent is working on. The thread and its changes are kept. Where the user hasn't let Muse run Trek, they're asked first, unless Muse's message began that turn." + IDS,
    inputSchema: shape({ thread_id: THREAD_ID, request_id: REQUEST_ID }, ["thread_id", "request_id"]),
    annotations: WRITE,
  },
  {
    name: "change_settings",
    title: "Change a setting",
    description: "Write. Changes how Trek looks or notifies on the user's computer, or the model or effort new threads start with. The user can undo it in Trek. Where they haven't let Muse run Trek, they're asked first.",
    inputSchema: shape({
      setting: one(["theme", "notifications", "default_model", "default_effort"], "Which one."),
      to: text("For theme: system, night or paper. For notifications: off, banner, sound or banner_and_sound. For default_model and default_effort, one that look_at models lists for the default agent."),
      request_id: REQUEST_ID,
    }, ["setting", "to", "request_id"]),
    annotations: WRITE,
  },
  {
    name: "write_note",
    title: "Write a note",
    description: "Write. Adds a note to the user's notes in Trek, or replaces the text of one when its note_id and version are given. The user can undo it in Trek. Where they haven't let Muse run Trek, they're asked first.",
    inputSchema: shape({
      note_id: text("The note to replace, as look_at notes gives it. Left out, a new note."),
      version: text("The note's version, as look_at gave it: if the note has changed since, nothing is written."),
      text: { type: "string", minLength: 1, maxLength: 20000, description: "The whole note, as Markdown. Its first line is its title." },
      request_id: REQUEST_ID,
    }, ["text", "request_id"]),
    annotations: WRITE,
  },
  {
    name: "turn_off",
    title: "Pause a bot or turn off a connection",
    description: "Write. Pauses one of the user's bots or their whole staff, or turns one of their connections off. It's kept and the user can turn it on again. Where they haven't let Muse run Trek, they're asked first.",
    inputSchema: shape({
      bot: text("The bot's name. One of bot, connection and staff."),
      connection: text("The connection's name."),
      staff: { type: "boolean", description: "The staff: every bot on it stops, and what they were on waits." },
      request_id: REQUEST_ID,
    }, ["request_id"]),
    annotations: WRITE,
  },
  {
    name: "start_thread",
    title: "Start a thread",
    description: "Sensitive write. Starts a coding agent in one shared project with the given prompt. The agent can read and change files and run commands in that project on the user's computer. Trek shows the user the whole prompt, the agent and its access on a card to allow or deny; only a supervised one starts without it, where they've let Muse run Trek. The result says whether it started, or where the card is; once they say yes it starts by itself." + IDS,
    inputSchema: shape({
      project: { type: "string", minLength: 1, maxLength: 200, description: "The project to work in. " + PROJECT },
      prompt: { type: "string", minLength: 1, maxLength: 6000, description: "The task, as the agent will read it." },
      access: one(["supervised", "auto_accept_edits", "auto", "full_access"], "How much it may do unasked: " + ACCESS + " supervised, if left out."),
      agent: text("The agent, as look_at models names it. The user's usual one, if left out."),
      model: text("The agent's model, as look_at models names it."),
      effort: one(["low", "medium", "high", "xhigh", "max"], "How hard the model thinks."),
      plan_mode: { type: "boolean", description: "Plan first, and wait for the user to approve the plan." },
      worktree: { type: "boolean", description: "Work in a separate copy of the project, on a branch of its own." },
      request_id: REQUEST_ID,
    }, ["project", "prompt", "request_id"]),
    annotations: SENSITIVE,
  },
  {
    name: "send_message",
    title: "Send a message",
    description: "Sensitive write. Sends one message to an existing thread's agent, which then acts on it in that thread's project, or to one of the user's bots. Trek shows the user the message on a card to allow or deny, unless they let Muse message that thread or it can do nothing unasked. The result says whether it was sent, or where the card is; once they say yes it's sent by itself." + IDS,
    inputSchema: shape({
      thread_id: THREAD_ID,
      bot: text("Instead of thread_id, the name of one of the user's bots."),
      message: { type: "string", minLength: 1, maxLength: 6000, description: "The message, as the agent will read it." },
      request_id: REQUEST_ID,
    }, ["message", "request_id"]),
    annotations: SENSITIVE,
  },
  {
    name: "answer_agent",
    title: "Answer an agent",
    description: "Sensitive write. Gives a thread's waiting agent an answer to its questions, or approves its plan or says what to change in it." + YES + " An approval the agent asks for has a card of its own in Trek already: this says where it is." + IDS,
    inputSchema: shape({
      thread_id: THREAD_ID,
      answers: { type: "array", maxItems: 12, items: { type: "string", maxLength: 6000 }, description: "For questions: one answer for each, in their order, each the text of an option or words of one's own." },
      plan: one(["approve", "change"], "For a plan."),
      feedback: text("With change: what to change.", 6000),
      request_id: REQUEST_ID,
    }, ["thread_id", "request_id"]),
    annotations: SENSITIVE,
  },
  {
    name: "change_access",
    title: "Change access",
    description: "Sensitive write. Changes how much a thread's agent may do without asking the user, or what new threads get." + YES + IDS,
    inputSchema: shape({
      thread_id: { ...THREAD_ID, description: THREAD_ID.description + " Left out, new threads' access." },
      access: one(["supervised", "auto_accept_edits", "auto", "full_access"], ACCESS),
      request_id: REQUEST_ID,
    }, ["access", "request_id"]),
    annotations: SENSITIVE,
  },
  {
    name: "act_on_thread",
    title: "Act on a thread",
    description: "Sensitive write. Does one thing to a thread that can't simply be put back: deletes it, takes back or repeats its last turn, copies it into a new thread, stops a sub-agent or work in its background, sends its agent the failing checks of its pull request, or goes on with it on the user's other account." + YES + IDS,
    inputSchema: shape({
      thread_id: THREAD_ID,
      action: one(["delete", "undo_last_turn", "retry_last_turn", "fork", "stop_background", "stop_sub_agent", "send_failed_checks", "continue_on_other_account"], "Which. Undoing and repeating a turn put its files back as they were before it."),
      item: text("For stop_background and stop_sub_agent: its id, as read_thread gives it."),
      request_id: REQUEST_ID,
    }, ["thread_id", "action", "request_id"]),
    annotations: SENSITIVE,
  },
  {
    name: "git_action",
    title: "Use git",
    description: "Sensitive write. Does one thing in a thread's or a project's repository: commits everything changed, pushes, switches branch, merges or removes the thread's worktree, or merges its pull request, has its conflicts resolved or runs its checks again." + YES + IDS,
    inputSchema: shape({
      thread_id: { ...THREAD_ID, description: THREAD_ID.description + " One of thread_id and project." },
      project: text("For commit, push and switch_branch, instead of a thread. " + PROJECT),
      action: one(["commit", "push", "switch_branch", "merge_worktree", "remove_worktree", "merge_pull_request", "fix_conflicts", "rerun_checks"], "Which."),
      message: text("For commit: its message.", 6000),
      branch: text("For switch_branch: the branch."),
      request_id: REQUEST_ID,
    }, ["action", "request_id"]),
    annotations: SENSITIVE,
  },
  {
    name: "connect",
    title: "Add or change a connection",
    description: "Sensitive write. Adds a connection from Trek's catalogue for the user's agents, signs in to one, turns one on, changes its values, signs out or removes it." + YES + " A sign-in opens in Trek for the user to finish. A password or a key is given only as a reference to where it's kept, and Trek fetches it on the user's computer after their yes: op://vault/item/field for 1Password, bw://item/field or bws://id for Bitwarden, doppler://project/config/NAME, infisical://project/environment/NAME, keychain://NAME for Trek's own. The key itself is refused.",
    inputSchema: shape({
      action: one(["add", "set_values", "sign_in", "turn_on", "sign_out", "remove"], "Which."),
      connection: text("The connection: its name in look_at catalog for add, else its name in look_at connections."),
      values: {
        type: "array",
        maxItems: 12,
        items: shape({ name: text("What look_at catalog calls it."), value: text("The value. For a key, a reference.", 2000) }, ["name", "value"]),
        description: "For add and set_values: what the connection needs.",
      },
      request_id: REQUEST_ID,
    }, ["action", "connection", "request_id"]),
    annotations: SENSITIVE,
  },
  {
    name: "manage_bot",
    title: "Hire or change a bot",
    description: "Sensitive write. Makes the user a new bot in Trek, starts a paused one again, or removes one." + YES,
    inputSchema: shape({
      action: one(["hire", "resume", "remove"], "Which."),
      bot: text("For resume and remove: the bot's name."),
      role: text("For hire: a role look_at bots lists."),
      name: text("For hire: its name."),
      instructions: text("For hire: how it should work.", 6000),
      agent: text("For hire: the agent it runs on."),
      schedule: text("For hire: when it works by itself, such as daily 09:00, weekdays 8:30 or every 4h."),
      routine: text("For hire: what it does then.", 6000),
      request_id: REQUEST_ID,
    }, ["action", "request_id"]),
    annotations: SENSITIVE,
  },
  {
    name: "manage_staff",
    title: "Ask or change the staff",
    description: "Sensitive write. The staff is those of the user's bots that work together: one leads and hands the others parts of what it's asked. This asks it for something, sets who is on it, starts a paused one again, lets it spend more today, or stops, goes on with or answers for one of its requests." + YES + IDS,
    inputSchema: shape({
      action: one(["ask", "set", "resume", "allow_more", "stop", "go_on", "send_part", "decline_part", "skip_part"], "allow_more raises today's spending limit by $5, of one bot or of them all. go_on is for a request that was cut off when Trek quit. send_part and decline_part are for a part that needs the user's yes before it leaves the computer; skip_part has the rest go on without one that's being worked on."),
      text: { type: "string", maxLength: 6000, description: "For ask: what's wanted, as the lead will read it." },
      lead: text("For set: the name of the bot that leads, one of Trek's own."),
      members: {
        type: "array",
        maxItems: 12,
        items: shape({ bot: text("Its name."), role: text("One of the roles look_at staff lists, or the bot's own. The one it has, if left out.") }, ["bot"]),
        description: "For set: every bot that's to be on the staff, the lead too. One left out leaves it.",
      },
      bot: text("For allow_more: the bot's name. All of them, if left out."),
      staff_request: text("For stop, go_on and the parts: the request's id, as look_at staff gives it.", 80),
      part: text("For send_part, decline_part and skip_part: the part's id.", 80),
      request_id: REQUEST_ID,
    }, ["action", "request_id"]),
    annotations: SENSITIVE,
  },
  {
    name: "manage_trek",
    title: "Change Trek",
    description: "Sensitive write. Clones a repository as a new project, deletes a note, adds or removes a permission rule for the user's agents, spends a credit that resets a plan's limit, or changes a setting that decides what agents do by themselves or where notifications go." + YES,
    inputSchema: shape({
      action: one(["clone_project", "delete_note", "add_rule", "remove_rule", "use_reset", "change_setting"], "Which."),
      url: text("For clone_project: the repository's address.", 2000),
      name: text("For clone_project: what to call it."),
      note_id: text("For delete_note."),
      kind: one(["command", "edit", "fetch", "tool"], "For a rule: what it's about."),
      pattern: text("For a rule: the commands, files, sites or tools it covers, such as git push *.", 2000),
      verdict: one(["allow", "ask", "deny"], "For a rule: what happens then."),
      agent: text("For use_reset: whose limit."),
      setting: one(["default_agent", "follow_up", "push", "push_when", "push_server", "new_push_topic", "auto_settle_days", "resume_interrupted", "continue_on_other_account"], "For change_setting."),
      to: text("For change_setting: on or off, a number of days, an agent, steer or queue for follow_up, away or always for push_when, an https address for push_server.", 2000),
      request_id: REQUEST_ID,
    }, ["action", "request_id"]),
    annotations: SENSITIVE,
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
