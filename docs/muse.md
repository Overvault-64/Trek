# Muse and Trek

[Muse](https://muse.ai) is Meta's AI agent. Trek's Bots section has two parts for it:

- **Muse in Bots**: muse.ai itself, in the bot's page, signed in to by the person in a browser
  profile of its own. Trek shows the page and does nothing in it. It's described in
  `.agents/skills/verify-trek/references/features/bots.md`, "Muse".
- **Muse using Trek**: a custom connector the person adds to their Muse, so it can say what their
  agents are doing and, where they let it, start work. This page is about that.

Code: `crates/trek-core/src/bots/muse_worker/` (the Worker), `muse_link.rs` (Trek's line to it),
`muse_control.rs` (keys, permission, how a call is read), `muse_says.rs` (every answer, word for
word), `crates/trek-app/src/workspace/muse_control.rs` (answering calls),
`crates/trek-app/src/bots/muse_settings.rs` and `muse_deploy.rs` (its settings),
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
   projects it may see. In those it can read the threads' titles and what their agents say: whole
   answers, and the latest note of one that's working.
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

## From the Muse app on the phone

Setting it up is done once, on the Mac, on muse.ai in Trek. The connection belongs to the person's
Muse account, so the Muse app on their phone has it too: they ask there, Muse calls Trek on the Mac,
and the answer comes back in that chat. The Mac has to be awake with Trek open.

Tried by hand on 2026-12-13, with the real Muse and a stand-in Trek behind a temporary address. On
muse.ai it made the connector from Trek's message the first time, took the key in its secure prompt
and listed all seven tools. It asked about the address three times before it had finished connecting,
and never again after **Always allow this site**. It started a thread, read its answer back, and told
of a no and of Trek being closed. It showed the new thread's id, which the tools have said not to
since. In the Muse app on an iPhone it answered questions, and the same approvals were in its Mac app.
**Not tried yet:** starting a thread or sending a message from the phone app, a Worker deployed to
Cloudflare, and the answers as they're worded now. [Meta's help
page](https://www.meta.com/help/superintelligence/1687253048996149/) says custom connectors are made
by asking Muse in its chat and kept in its Secure Credentials Store. It names no limit to the web,
and doesn't say the phone app has them either.

### What Muse hears

Every answer is a few plain sentences, as it ends up in a chat on a phone: names and not ids, what
needs the person first, "5 min ago" and not a date. "What are my agents doing?" is one call:

```
2 agents wait for an answer, and 1 is working.

Waiting for an answer in Trek on the iPhone or the Mac:
- “Fix the checkout form” in acorn asks for an approval to run “./scripts/migrate.sh --apply” (its agent's words). [id 01a3…]
- “Tidy the readme” in acorn needs a yes to start. [id 01a2…]

Working:
- “Update the docs” in acorn has been working for 12 min. Its agent's latest note: “Running the tests now.” [id 01a1…]

Lately:
- “Add dark mode” in birch finished 5 min ago. Its agent's answer begins: “Dark mode is in, and the tests pass.” [id 01a0…]
- “Delete old logs” in acorn wasn't started: the answer in Trek was no, 20 min ago.
```

An id in brackets is what Muse's next call takes, and the tools' descriptions say not to show it; the
person never handles one, nor a `request_id`.
A project goes by its name. Titles and agents' words are in quotes they can't close, and a whole
answer is under a line that says an agent wrote it.

**Where to say yes** is in every answer that waits for one, and is only where a yes can be given: on
the iPhone (or iPad) when one is paired, the Mac takes calls from it, and for a card of Muse's, its
Trek shows the whole request and can allow it. An iPhone app says it can when it connects (`can` in
[MOBILE.md](MOBILE.md), "Handshake"); one from before that can only say no to Muse, so then it's "in
Trek on the Mac".

**After the yes** it goes ahead by itself. Trek can't speak to Muse first: a yes within 20 seconds is
in the answer Muse is waiting for, and a later one is there when the person asks. "Did it start?" and
"What did it say?" are `read_thread` with the id from before, or `list_threads` in a new chat. A start
that was turned down, or that nobody answered, leaves no thread and is still told of for a day (a
week, by its id). When the Mac is asleep or Trek is closed, the answer is "Trek is closed, or its
computer is asleep or offline."; the Worker can't tell which.

### How many times the person is asked

| | Muse | Trek |
|---|---|---|
| A question | Before it reaches the Worker's address, until the person picks **Always allow this site**. **Allow once** is one network request, and a question takes several. | Nothing |
| Starting a thread | The same. It may also ask in the chat before it goes ahead. | Once, with the whole prompt. Then for each edit, command or web page its agent wants, as it works. |
| Sending a message | The same. | Once, every time. Then whatever that thread asks at the access it has. |
| Stopping a thread | The same. | Nothing for work Muse's own words began in its thread. Once for any other. |

So a start is one yes in Trek before anything runs, and more only if its agent wants to change
something. **Start threads without asking me** takes away that first one, in one project, and no other;
it's off until the person turns it on. What Muse asks is Meta's: for connectors it lists, its
guidelines have a sensitive write asked about on every use. Trek counts none of that as a yes.

### Trying it by hand

Nothing on muse.ai or in the Muse app can be tested by a machine (its terms rule that out), so this is
the check, for a person with their own Muse. It takes about ten minutes.

On the Mac, once:

1. In Trek, open **Bots**, **Connect**, **Muse**, and sign in on its page.
2. In its settings, under **Let Muse use Trek**, press **Deploy** and sign in to Cloudflare if it asks.
   The address fills itself in. Press **Turn on**: it says **Connected**.
3. Under **Muse may**, pick **Read and start work**, and switch on one project. Leave **Start threads
   without asking me** off.
4. **Copy** the message for Muse and send it in Muse's chat. If Muse has a Trek connector already, ask
   it to delete that one first. When Muse asks for the token in its private box, **Copy** the key in
   Trek and paste it there. When it asks to reach the address, pick **Always allow this site**.
5. Press **Test** in Trek: "It works". Leave the Mac awake with Trek open.

On the phone, type these in the Muse app, in any chat (put the project's name for *acorn*):

| Type | What should come back |
|---|---|
| **What are my agents doing in Trek?** | Who waits for you, who's working and what finished, by name, with no ids. Nothing to allow in Trek. |
| **Start a thread in acorn: say what this project is, and change nothing.** | It hasn't started, and needs a yes in Trek, on the Mac (or the iPhone, if its Trek is new enough to give one). The card there has your words, whole. Press **Allow**. |
| **Did it start, and what did it say?** | That it's working, or finished, and then what its agent said. |
| **Tell it to say that again in one sentence.** | It isn't sent yet, and needs a yes in Trek. This time press **Deny**. Ask **Did it go?**: the answer in Trek was no, and nothing was sent. |
| Quit Trek on the Mac, then: **What are my agents doing now?** | Trek is closed, or its computer is asleep or offline. Open Trek again, and it answers again. |

Worth writing down: how often Muse itself asked, and whether it showed an id. If it says it can't
reach Trek at all, look at Muse's settings in Trek: it should say **Connected**.

## In Trek's iPhone app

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

A card is on its thread on the phone as on the computer, with **Allow** and **Deny**. One longer than
fits is opened in full before Allow takes it. It's news like any approval: with notifications on,
"Needs your approval: Muse wants to start “…”" comes when the app is closed, and tapping it opens the
thread with the card. Deny leads back to the threads, as a thread Muse asked to start goes with the
answer.

## What Muse can do

Meta's connector guidelines ([platform.muse.ai/docs](https://platform.muse.ai/docs)) class each
tool as a read, a write or a sensitive write. The descriptions start with the class and state what
the tool does; none tells Muse when to use it. The MCP annotations say the same.

| Tool | Class | Says or does |
|---|---|---|
| `list_threads` | Read | What the agents are doing: up to 10 waiting for the person, 10 working, and the latest 5 that finished, failed or are paused, with the start of their agents' words. In one `project`, or those with the words of `find` in the title |
| `read_thread` | Read | How one thread stands, and its agent's latest answer, up to 8,000 characters |
| `needs_you` | Read | The threads waiting for the person, for what kind of answer, and where it's given. Of an approval, here and in the other two, a few words of what it's for (below) |
| `list_projects` | Read | The shared projects, by name |
| `start_thread` | Sensitive write | A new thread in a shared project, after the person's yes |
| `send_message` | Sensitive write | A message to a thread, after the person's yes, every time |
| `stop_thread` | Write | Stops a thread's turn: at once when it's Muse's own words at work in a thread Muse started, any other after the person's yes |

A thread Muse starts is titled as any other: by its first line, then by a short title once its agent
has answered. **From Muse** in the thread says where it came from.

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
| A message has a thread of the person's use a secret they allowed in that project | "Allow in this project" is for the person's own work. In a turn Muse's words began, its sub-agents, and any thread started or carried on from one Muse has written in, each use of a secret asks, once at a time, and the card says why. The person's next message makes that thread's turns theirs again. Paying and opening a checkout ask every time anywhere. |
| The agent takes Muse's words for the person's | The message says it's from Muse and is outside text, between random marks made for it, and the thread shows it under **From Muse**. Put back in the composer to edit, it still begins "From Muse:" and picks no one to consult, and shortened for another agent to carry on from, it's still between its marks. An `@file` in it attaches nothing. |
| The card hides what it's asking | Over 6,000 characters or with control characters in it, a call is refused. Characters that draw nothing or turn text around are taken out (what picks an emoji's look or joins two stays only in an emoji), and long stretches of blanks and empty lines closed up, before it's shown: what's shown is what's sent. When it's more than fits, Allow waits until its end has been scrolled to, in a side pane too (on the phone, until it's opened in full). An Allow from a device that doesn't say the whole of it was there to read is refused, so an iPhone app from before this can only say no, and Muse isn't told to send the person there. |
| The person is asked until they give in | 3 cards at most at once. After 3 noes in an hour with no yes between, Muse asks for nothing more in that hour. The noes are counted in memory too. |
| Muse is used to read what's here | Only shared projects. An answer has Trek's known secrets, anything shaped like a secret, and the home folder's path cut out. But an agent's answer can quote the project: **sharing a project means Muse, and so Meta, may be told what its agents say about it.** |
| What an approval is for says too much, or is there to talk Muse or the person into a yes | It's there so the person can tell whether it's worth going to look. Of a command there are its first four plain words at most, up to the first option's value, quote, address or anything shaped like a key, with "…" where there's more: "run “git push --force …”". Of an edit there's the file's name, of a web page its site, of a tool its name, and of anything else only that it's an approval. It's in quotes it can't close, said to be the agent's words. No tool takes the yes: that's on the card, under all of it. A password written as a plain word right after a command would get through. |
| A retry starts a second thread | Each action has a `request_id`, kept a week as a hash. The same one gets what became of the first; the same one with other arguments is refused. |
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
the person, then says it waits and where; `read_thread`, or the same `request_id`, says later what
became of it. The card stays up an hour at most. While a Mac sleeps that hour stops, so by the clock
it can be there longer; nothing is done with it without the person either way. A message of the
person's in that thread takes it down, as it does any other. With no line open, Muse hears that Trek
is closed or its computer asleep or offline, and for a start, message or stop that nothing was done.
The line closes with 4000 when another Trek takes over, 4001 when turned off.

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

Nothing is tested on muse.ai by a machine: Meta has no way to message Muse but by hand, and its terms
rule out automating it. "Trying it by hand", above, is that check.
