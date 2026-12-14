# Muse and Trek

[Muse](https://muse.ai) is Meta's AI agent. Trek's Bots section has two parts for it:

- **Muse in Bots**: muse.ai itself, in the bot's page, signed in to by the person in a browser
  profile of its own. Trek shows the page and does nothing in it. It's described in
  `.agents/skills/verify-trek/references/features/bots.md`, "Muse".
- **Muse using Trek**: a custom connector the person adds to their Muse, so it can say what their
  agents are doing and, where they let it, start work. This page is about that.

Code: `crates/trek-core/src/bots/muse_worker/` (the Worker), `muse_link.rs` (Trek's line to it),
`muse_control.rs` (keys, permission, how a call is read), `crates/trek-app/src/workspace/muse_control.rs`
(answering calls), `crates/trek-app/src/bots/muse_settings.rs` and `muse_deploy.rs` (its settings),
`crates/trek-app/src/remote/muse.rs` and `ios/Trek/Views/Integrations/MuseView.swift` (the iPhone's).

## The way through

```
Muse (Meta's cloud) ──HTTPS, Muse's key──▶ the person's Worker ◀──WebSocket, Trek's key── Trek
                        POST /mcp                                      GET /trek
```

Muse runs in Meta's cloud, so it can only call a public HTTPS address. Trek runs no server and
nothing listens on the person's computer, so they meet at a small Cloudflare Worker in the
person's own account, as a bot's replies do ([bot-replies.md](bot-replies.md)). Trek connects out
to it and holds the line open. Trek deploys nothing but when the person presses **Deploy**.

## Setting it up

In Bots, open Muse's settings, **Let Muse use Trek**:

1. **Deploy**. It runs `npx wrangler@4 deploy` on the folder Trek wrote (`bots/muse-worker` in
   Trek's data folder) in a terminal right there. The first time, wrangler opens Cloudflare's
   sign-in in the browser; with several accounts it asks which, and with no workers.dev name it
   asks for one, all answered in that terminal. **Stop** ends it. On a computer without Node.js,
   Trek installs its own first, as it does for agents. **Copy command** is the same for a terminal
   of the person's.
2. Check the address and press **Turn on**. It says Connected. After **Deploy** the address is
   filled in, from the report wrangler writes of the run (`WRANGLER_OUTPUT_FILE_PATH`), never read
   off the screen; after **Copy command** it's pasted. Nothing is on before Turn on.
3. Under **Muse may**, keep **Read only** or pick **Read and start work**, and switch on the
   projects it may see.
4. **Copy** the message for Muse and send it in Muse's chat. Muse asks for the key in its secure
   credentials prompt: **Copy** the key and paste it there, never in the chat.
5. Muse asks before each request it makes: "Allow Muse to share information with <address>?" Pick
   **Always allow this site**. **Allow once** lets through one request, and one question takes
   several. It covers only the person's own Worker at that address, and Trek still asks for its own
   yes. Muse keeps it, and the connector, with the account: they're there in Muse's apps too.
6. **Test** calls Trek as Muse would, with Muse's key, through the Worker and back.

**Turn off** stops every call at once and takes Muse's cards down. Whatever is running in a thread
Muse started stops too, in the background as well: the agent's session there ends. In a thread of
the person's, a turn one of its messages began stops, whatever the person has added to it since, and
so do the sub-agents and servers such a turn left running, whatever the thread has gone on to. One
paused at a usage limit doesn't go on when it resets, and one Trek's quitting cut off isn't offered
to resume.

**Replace** does the same, since whoever had the old key may have asked for it, makes both keys new
and connects again: the new one goes in Muse's secure prompt. When the Worker doesn't know the new
key (it was deployed with another), **Deploy** is there again, and Trek connects when it's done. Back to **Read only**, or with a
project switched off, its cards and unsent messages there go, and what's running goes on. Removing
Muse from Bots turns it off and deletes the keys and the folder. Trek doesn't delete the Worker:
`npx wrangler delete --name trek-muse` does.

## On the iPhone

The iPhone app's Bots lists Muse once it's been added on the computer, with how it stands: off,
connected, or that the Worker can't be reached (why stays on the computer: it can hold the
address). Its page has what Muse may do and where, its Activity, and two buttons:

- **Open Muse** leaves Trek for `https://muse.ai/chat`. The Muse app claims that address (Meta's
  [app link file](https://app-site-association.cdn-apple.com/a/v1/muse.ai)) and not the bare
  muse.ai, so iOS opens the app where it's installed; in a browser it leads to muse.ai. Trek's app
  shows none of Muse itself.
- **Turn off** is the one on the computer, done there at once.

Everything that gives Muse more stays on the computer: turning it on, starting work, a project,
starts without asking, the keys. There's no request for any of them, so a phone that's been taken
over can't make one up. The page never gets the Worker's address or a key.

A card is on its thread on the phone as on the computer, and it's news like any approval: with
notifications on, "Needs your approval: Muse wants to start “…”" comes when the app is closed, and
tapping it opens the thread with the card. Deny leads back to the threads, as a thread Muse asked to
start goes with the answer.

## What Muse can do

Meta's connector guidelines ([platform.muse.ai/docs](https://platform.muse.ai/docs)) class each
tool as a read, a write or a sensitive write. The descriptions start with the class and state what
the tool does; none tells Muse when to use it. The MCP annotations say the same.

| Tool | Class | Gives or does |
|---|---|---|
| `list_projects` | Read | The shared projects: an id and a name |
| `list_threads` | Read | Their most recent 40 threads: id, title, project, state, when last active |
| `read_thread` | Read | One thread's state and its agent's latest answer, up to 8,000 characters |
| `needs_you` | Read | The threads waiting for the person, and for what kind of answer. Of an approval, a few words of what it's for (below) |
| `start_thread` | Sensitive write | A new thread in a shared project, after the person's yes |
| `send_message` | Sensitive write | A message to a thread, after the person's yes, every time |
| `stop_thread` | Write | Stops a thread's turn: at once when it's Muse's own words at work in a thread Muse started, any other after the person's yes |

A thread Muse starts is titled as any other: by its first line, then by a short title once its agent
has answered. The ids in an answer are for Muse's next call, and the tools' descriptions say not to
show them.

No tool gives a file, where one is, a setting, an account, a secret, or how much access a thread has,
and one that failed says only that it did. None answers an approval, a question or a plan, and a
message to a thread that's waiting for one is refused, since it could be taken for the answer. So is
one to a thread that's still working or paused at a usage limit, since it would run later. Threads of
bots, sub-agents, side chats, Editor mode, other computers, other apps (gone on with in Trek or not)
and no project aren't there for Muse. Nor is what's made from one of them: its forks, what it's handed off to, and the threads its
agent starts. Trek kept no record of that before, so the first time it opens its threads with this,
every fork made until then (a thread named "… (fork)") is hidden from Muse as well, and stays so.

Every call is in the bot's Activity: when, which tool, what it was about, and what came of it. So is
being turned on or off, and each request that went unanswered because of it.
Reads, retries and refusals make room first, so a flood of them never pushes out what was done. A
request the Worker turns away (a wrong key, too many) never reaches Trek, and isn't there. A call
Trek can't read is noted without what was in it.

## Threat model

Muse reads the person's email, web pages and whatever else is connected to it. **Any call may be
the result of a prompt injection**, made with the right key and in perfect form. Starting a thread
runs code on the person's computer. So the key says only where a call came from, not that the
person wants it.

| What could go wrong | What holds |
|---|---|
| Muse is talked into running something here | Off until turned on, and then read only with no project. Starting is another switch. Each start shows the whole prompt, the project, the agent and its access on a card in Trek, or on the phone, and does nothing without a yes. |
| The person allows starts in a project ahead of time, and an injected one comes | **Start threads without asking me** is per project, off by default, and only for starts. A thread on Claude Code asks before every edit, command and web page, whatever the person's own rules in Trek or Claude Code's settings allow, and before it reads, searches or lists anything outside the project. That goes for Claude Code's own folder too, where old transcripts are, and its memory of the project is off. It has no connections and none of Trek's tools (its Browser, secrets, other threads' transcripts). Claude Code has only its tools for working in a folder there, by name: none that messages the person's other sessions, publishes a page, starts a cloud agent or a schedule, runs a skill, or starts sub-agents. Codex runs commands in its read-only sandbox without asking: they change nothing and reach no network, but they can read any file on the computer, and Trek hears of them only as they run. So a start on Codex always asks. At most 3 threads work, wait for the person or wait out a usage limit at once, and 6 start in an hour. |
| An injected start reads the project and reports it | A thread reads its own project without asking, and Muse can read its answer. **Allowing starts without asking in a project lets Muse learn whatever is in that folder**, `.env` files included but for what's cut out of every answer (below). |
| A thread of Muse's is given more access | It stays at asking first, however the level is picked (the composer, the palette, a shortcut, the phone), and on an agent that keeps to what it's given. So do its forks, side chats, sub-agents and the threads that carry on from it, and one kept with more than that is read back with the least. That's kept on the thread, so it holds with Muse turned off or removed. |
| A message steers a thread that has Full access | A message is asked about every time, with no "always" and no "for the session". The card says the thread's agent and access, and when either has changed by the yes, nothing is sent. Another agent the person has picked there waits for their own next message. One that waits for the agent's update to finish is held to the same, and dropped if either changed in the meantime. The same goes for a start, and a yes to a stop is for the turn that was running when Muse asked. |
| The agent takes Muse's words for the person's | The message says it's from Muse and is outside text, between random marks made for it, and the thread shows it under **From Muse**. Put back in the composer to edit, it still begins "From Muse:" and picks no one to consult, and shortened for another agent to carry on from, it's still between its marks. An `@file` in it attaches nothing. |
| The card hides what it's asking | Over 6,000 characters or with control characters in it, a call is refused. Characters that draw nothing or turn text around are taken out (what picks an emoji's look or joins two stays only in an emoji), and long stretches of blanks and empty lines closed up, before it's shown: what's shown is what's sent. When it's more than fits, Allow waits until its end has been scrolled to, in a side pane too (on the phone, until it's opened in full). An Allow from a device that doesn't say the whole of it was there to read is refused, so an iPhone app from before this can only say no. |
| The person is asked until they give in | 3 cards at most at once. After 3 noes in an hour with no yes between, Muse asks for nothing more in that hour. The noes are counted in memory too. |
| Muse is used to read what's here | Only shared projects. An answer has Trek's known secrets, anything shaped like a secret, and the home folder's path cut out. But an agent's answer can quote the project: **sharing a project means Muse, and so Meta, may be told what its agents say about it.** |
| What an approval is for says too much, or is there to talk Muse or the person into a yes | It's there so the person can tell whether it's worth going to look. Of a command there are its first four plain words at most, up to the first option's value, quote, address or anything shaped like a key, with "…" where there's more: "run “git push --force …”". Of an edit there's the file's name, of a web page its site, of a tool its name, and of anything else only that it's an approval. It's in quotes it can't close, said to be the agent's words. No tool takes the yes: that's on the card, under all of it. A password written as a plain word right after a command would get through. |
| A retry starts a second thread | Each action has a `request_id`, kept a week as a hash. The same one gets the first call's result; the same one with other arguments is refused. |
| A call arrives while the computer sleeps, and is acted on hours later | Trek takes a call and begins only when the Worker still wants it, and says so within 10 seconds by the clock. One given up on is dropped. |
| A flood of calls | 60 a minute at the Worker and again in Trek, 64 KB each and sent within 10 seconds, 8 at once, 20 messages and 20 stops an hour. Trek keeps the hourly counts in memory, so they start again when Trek does and on **Turn off**; what asks first still asks. |
| Muse's key leaks | It reads what the person shared, and its actions still wait for their yes. **Replace** ends it at once. |
| Trek's key leaks | Whoever has it could stand in for Trek, and answer Muse's calls with anything. It never leaves the keychain but for the Worker; Trek says "Another Trek is connected" and **Replace** ends it. |
| The Worker, or the Cloudflare account, is taken over | It can read the calls and answers passing through, and make calls up. Trek checks everything itself, so it gains what Muse's key gives and no more. |
| A web page calls the Worker | It has no key, and gets no CORS header. A browser's request is refused unless it's from Meta's own sites. |

Not covered:

- The person saying yes to something harmful they read on the card.
- What an agent's own settings do that Trek can't turn off: Claude Code runs the hooks in
  `~/.claude/settings.json` and the project's `.claude/settings.json`; Codex runs what its own rules
  allow, and has its own sub-agents. (A `Read(…)` or `additionalDirectories` there doesn't let a
  thread of Muse's read outside the project: it still asks.)
- The instructions the person wrote for their agents, `~/.claude/CLAUDE.md` and the project's among
  them: they're in the prompt of every thread, so one of Muse's can say what's in them.
- What a thread of the person's can do once they've allowed a message into it: it has that thread's
  access, connections and tools. A thread it starts goes on after **Turn off**, as the person's own
  would, and so does a command it leaves running that its agent doesn't tell Trek of.
- Someone who can already run programs as the person on this computer.
- Use of the Worker's daily limit. Anyone can send it requests. One without a key of the right
  form is refused at the door; one with a made-up key is looked at by the Durable Object first.

## Keys

Two, each 64 random hex, made when the Worker's folder is. They're in the keychain under
`bot-muse:<bot id>`, never in `bots.json`, and registered with the session scrubber.

- **Muse's key** opens `POST /mcp`. It goes from Trek to Muse's secure prompt by the clipboard (on
  a Mac marked concealed and kept off other devices), and is cleared from it after a minute if it's
  still there.
- **Trek's key** opens `GET /trek`. Only its SHA-256 is in the folder that's deployed (`OWNER`).

The Worker keeps the two hashes and nothing else. Keys are compared by hash in constant time. Trek
checks Muse's again itself. On **Replace**, the next hello carries both new hashes, and the Worker
drops the old ones in the same write. A line opened with a key that has since been replaced has no
say.

## The Worker's protocol

`POST /mcp` is MCP over Streamable HTTP without sessions: one JSON-RPC message in, one JSON answer
out (`initialize`, `ping`, `tools/list`, `tools/call`; notifications get 202, `GET` gets 405). It
speaks 2025-11-25, 2025-06-18 and 2025-03-26; a newer `MCP-Protocol-Version` gets a plain 400, the
sign for such a client to fall back. A wrong key gets 401.

`GET /trek` is a WebSocket of JSON frames (`v` 1), with `ping` and `pong` as text:

| From | Frame | |
|---|---|---|
| Trek | `hello {v, trek, muse}` | The hashes of the keys to take from now on |
| Worker | `ready {v}` | They're taken, and this line is the one |
| Worker | `call {id, key, tool, args}` | Muse's call, with the hash of the key it came with |
| Trek | `take {id}` | Trek is awake and has it |
| Worker | `go {id}` or `gone {id}` | Begin, or it was given up on |
| Trek | `answer {id, text, error}` | |

Trek has 5 seconds to take a call and 28 to answer. A start, message or stop waits 20 seconds for
the person, then answers `waiting_for_user`; the same `request_id` later gets the result. The card
stays up an hour at most. While a Mac sleeps that hour stops, so by the clock it can be there longer;
nothing is done with it without the person either way. A message of the person's in that thread takes it down, as it does any
other. With no line open, Muse hears that Trek is closed, asleep or offline and that
nothing was done. The line closes with 4000 when another Trek takes over, 4001 when turned off.

`DELETE /trek` forgets Muse's key and closes the line.

The Worker logs nothing and stores no call, answer or text (observability is off, and nothing in
it writes a log). Cloudflare itself sees what passes, as it ends the TLS.

A thread of Muse's that Trek no longer has doesn't come back through an import: a session that begins
with Muse's words is passed over, whichever agent it was with.

## Testing

Claude Code's part (an `ask` rule holds over an `allow` in the person's or the project's settings,
and over its sandbox's leave to run commands unasked; `--tools` leaves the session only the tools
named; a read beyond the project asks, its own folder included, and its memory stays out) was
checked against Claude Code 2.1.346 on 2026-12-13, with a stand-in for the model and a home made for
the test. wrangler's was checked the same day with 4.173.1 and a stand-in for Cloudflare: the
sign-in, two accounts, a new workers.dev name, and a deploy that's refused.

- `node --test crates/trek-core/src/bots/muse_worker/worker.test.mjs`: the Worker.
- `cargo test -p trek-agents --test rules_live -- --ignored --test-threads=1 claude`: the real Claude
  Code, as above.
- `cargo test -p trek-core --lib bots::muse`: keys, calls, marks, the line.
- `cargo test -p trek-app --test muse_control`: every call, against what it did here.
- `crates/trek-app/src/panels/browser/fixtures/muse_control.py`: the whole way, with the Worker in
  `wrangler dev` on this computer, isolated Trek, and an MCP client in Muse's place. Deploy is
  pressed for real too: wrangler runs in Trek's terminal and deploys to a stand-in for Cloudflare.

Nothing is tested on muse.ai: Meta has no way to message Muse but by hand, and its terms rule out
automating it.
