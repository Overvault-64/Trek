# The product digest, and events that start work

Two ways work reaches the bot staff (`.agents/skills/verify-trek/references/features/bots.md`,
"Staff") without the owner typing it: a digest of how their product is doing, on a schedule, and an
event a bot was told to watch for. Everything here is off until the owner turns it on.

## The product digest

A routine of Trek's own, not a bot. On its schedule (or with **Make one now**) it reads the sources
that are on, writes a short digest and hands it to whoever on the staff has the role
*Product digest*, as a task over the staff's bus. (A staff from before that role had this name goes
on as it was.)

| Source | What's read | Where from |
| --- | --- | --- |
| Sentry | New errors, and ones that are rising: title, how often, how many people | The Sentry connection |
| App Store | Reviews, TestFlight crash reports and feedback, a day's downloads and proceeds | App Store Connect, on a Mac |
| GitHub | New issues, pull requests from others, stars, failed runs on the main branch | The GitHub connection |

### What runs where

```
this computer                                                     │ outside
                                                                  │
 Sentry ─┐  fixed list of   ┌─────────┐  ┌────────┐  ┌─────────┐   │
 Apple  ─┼─ read calls ────▶│ fields  │─▶│ redact │─▶│ compose │───┼─▶ (a Grok Bot routine, after
 GitHub ─┘  (Trek's code)   │ picked  │  └────────┘  └────┬────┘   │    the owner's OK)
                            └─────────┘                   ▼        │
                                                    staff's state, │
                                                    trail, card    │
```

- **No model reads the raw data.** Trek's own code makes the calls, picks the fields, redacts and
  writes. A digest costs nothing to make, and what a stranger wrote can't talk anything into
  anything on the way.
- The calls are a fixed list (`trek_core::staff::digest::CALLS`). Each is checked again as it's
  made, against the same rules a bot's calls are: one that isn't a plain read isn't made.
- The connections are the user's own, with the sign-ins Trek already has. Nothing new is stored
  but what's chosen in the tab: which project, app and repository, and the vendor number sales
  reports need.

### What leaves the computer

The digest's text, and only if its reader is a routine outside Trek. Then it waits on a card that
shows it whole. **Send without asking** skips the card for that one bot; it's off until the owner turns it on, and off
again if another bot gets the role or the staff's file is changed outside Trek. A reader that is one of Trek's own bots gets
it in a thread of its own, and its words go to that bot's model like any other message.

What's in the digest is what's in the card: the text is made once, stored, shown and sent. It stays
readable in the staff's requests and its trail.

Never read into it at all: reviewers', testers', reporters' and authors' names, logins and emails,
tester and device ids, stack traces, the bodies of issues and pull requests, App Review's contact
fields, repository owners. What free text is left (titles, reviews, feedback) goes through
`trek_core::staff::redact`, which takes out:

- keys, tokens, passwords, private keys, and every secret Trek gave an agent this session;
- emails, web addresses, IP addresses, phone and other long numbers;
- ids: UUIDs, device ids, long hexadecimal;
- paths, with whatever user name is in them;
- people: the names and logins the sources gave for that same data, the computer's own user and
  devices, @handles, and names after words that introduce one ("my name is", "regards").

Code can't know every name. A person mentioned in the middle of a review's sentence may get past,
which is why the card is on by default.

### Threats, and what stops each

| Threat | What stops it |
| --- | --- |
| A review or an issue's title gives orders | It's on one line, marked `>`, inside a text that says quoted lines are information. Trek's own words and markup in it are broken up. Its reader is asked about every edit and command in that thread, as with any answer from outside. |
| A secret or an email in an error's title | Taken out before the text is stored, so it's in no card, trail, log or backup. |
| The digest runs twice after sleep, or after a crash | The run is written down before it starts, and what was reported is written with the digest in one save. A missed time happens once. |
| A flood (500 new issues) | Each list is one call of at most 100. A section shows five and counts the rest; the whole is at most 5,000 characters. |
| The same thing reported again and again | Each finding has an id, kept; it's told once. An error that rises again after it settled is told again. |
| Digests piling up while the owner is away | While one waits or is being read, no other is made. The next covers the time since. |
| No network | Nothing is noted as read. It's tried again every half hour. With one source down, the others go and the digest says which is missing. |
| A day's limit reached, or Staff paused | Nothing is made while paused. At a limit the digest waits with its reason, like any task. Grok Bot's six runs an hour count it. |
| It can't be delivered | What was in it counts as news again, and goes with the next. |
| The reader isn't on the staff, or its Replies are off | No digest is made, and the tab says what to do. |
| The reader does more than read | It has the access it had, no more: a digest is text. |

### Drafts come back

The reader is told how to propose a post: each in `<draft for="X">…</draft>`. Trek takes those out
of its answer and puts them at the top of Staff as drafts that need the owner: the text, **Copy** and
**Open X**. The same goes for the tasks the chief of staff gives that bot.

- Trek never posts, replies, likes or follows. **Open** opens a page in the browser; for X, Bluesky
  and Threads with the text filled in, as their share links do.
- Where a post would go is the owner's to say; the bot asks once if it doesn't know. The address
  its button opens is Trek's, from a list of places it knows; for any other there's Copy alone. A draft that answers a post may name it;
  Trek rebuilds that address from its parts and drops anything that isn't a post on that place.
- A draft is shown as plain text. Twenty wait at most, five from one answer.

### The chief of staff's tasks to the marketing lead

The staff already carries them: the chief hands the task to Trek, Trek checks it, the owner allows it,
and the routine gets it as `kind: task` with a signed way back. What was missing was the way back
for a post, which is drafts. The old webhook the two used directly can be turned off; that's done at
grok.com by its owner.

## Events that start work

A bot can start by itself when something happens. Each is a switch in the bot's settings, under
**Starts by itself**, off until it's turned on, and reads as a sentence: *An error in **kite** has
happened more than **50** times. Then Quill does this: …* The sentence after it is the owner's.

| Event | Matches when | Read from | Offered to a bot with |
| --- | --- | --- | --- |
| An error happens too often | An open error in one Sentry project has happened more times than the owner picked | Sentry's `search_issues`, the digest's own call | That Sentry connection |
| An email you're waiting for | It fits the rule the owner picked (below) | One Gmail inbox the owner names: who wrote, the subject and when | That mailbox |
| Something is due within 48 hours | Something due at school, a reminder with a date, or an event called a deadline | Calendar feeds, Apple's Reminders and Calendar | Any of those |
| Two things are at the same time | Two timed things in the next 7 days overlap, neither declined nor in a calendar the owner only follows | Apple's Calendar and calendar feeds | Either of those |

Which emails count is one of these (`events::Rule`), read from the sender and the subject alone:

| Rule | Matches when |
| --- | --- |
| From someone or about something I name | The sender is one of the people the owner named (an address, a domain, or the name they write under), or the subject has one of the words they named. With neither filled in, nothing is read. |
| It looks like a bill, or an invitation | The subject says so; newsletters don't count |
| It looks like a recruiter's | The sender or the subject does; lists of jobs and newsletters don't. Offered to a bot made from the Career template (docs/career.md), and to one that uses it already. |

The last was the only one once. It's still saved under that name (`recruiter`), so a bot from then
goes on as it was. The others are saved apart (`email`), where an older Trek doesn't look: it reads
the file, and that bot just doesn't start on an email there. Changing the names keeps what came since
the last look; changing the rule or the inbox starts from now.

### What runs where

Trek looks every 15 minutes, on this computer, for each bot with a switch on. Looking and matching
are ordinary code (`trek_core::bots::events`): no model runs and nothing is spent until something has
matched. Nothing is asked for a bot that's paused, at its limit, that an edit made outside Trek waits
for, or that may not start anything yet. The last has an exception: what a switch looks in is read
once, to learn what's there already, when the switch was turned on or set to something else, or when
the bot has it again. An inbox never is.

Then the bot starts in a thread of its own, with what happened quoted and the owner's sentence after
it.

What leaves the computer is the question to Sentry or Google, with the sign-in the owner added, and
then what the bot's own agent sends its provider, as in any of its threads. An email's text is never
asked for; the first words of it that Google's summary of a conversation may have are dropped unread.

### Once, and how often

- **What matched is written down before the bot starts**, as a fingerprint, and is kept for longer
  than it could match again (errors: the last 2,000 that matched, however long they were quiet). If it
  can't be written down, nothing starts. So sleep, a restart or a crash never starts it twice; a crash
  in the moment between costs that one start. When the bot's thread can't be made (its agent isn't one
  a bot may run on, its folder is gone), neither what happened nor one of the day's starts is used up: it's tried again an
  hour later.
- **What's there when a switch is turned on doesn't count**, nor what's there after another project,
  number or mailbox is picked, after a grant comes back, in a calendar or list the bot is given later,
  or after the clock was more than an hour ahead.
- **An inbox is the connection's name and the account it's signed in to**, as they were when the owner
  turned it on, never its place in a list. Signed in to as someone else, or again where the sign-in
  doesn't say who (so Trek can't tell it's the same), or removed or renamed, it's another inbox: the
  switch goes off, the page says why, and the owner turns it on again for the one they want. While
  it's signed out, nothing is read.
- A deadline is known by its title, as some calendars give everything a new id each time. Moved by an
  hour it's the same one, in two calendars it's one, and a reminder for every day starts one piece of
  work, not one a day. A clash is known by its two titles; two of the same title that start together
  are one thing in two calendars. An error is known by its project and its number there.
- **What's found in one look is one piece of work**, whatever kinds it's of. Ten of a kind are named
  and the rest counted.
- **A bot starts at most 4 times a day** (1, 2, 4 or 8, as the owner picks), an hour apart, and never
  while something an event started is still going or waits for the owner. What comes meanwhile is in the next, if
  it's still so then: a deadline that has passed isn't.
- With more than 100 matches at once, what's new among them can't be told: that's one piece of work,
  then none until there are fewer, and the page says so. The first look at fewer only learns what's
  there. The same goes for more than 200 events or overdue reminders, which is as many as macOS is
  asked for at once. Of a mailbox the 200 newest conversations are looked at; the bot's activity says when there
  were more.

### Threats, and what stops each

| Threat | What stops it |
| --- | --- |
| One event starts work twice | See above. |
| A flood, or a week asleep | One piece of work, then an hour's wait and the day's limit. |
| An event's words give orders | They're on one line each, quoted as someone else's, and redacted of keys and tokens; an error's title is redacted as the digest's are. The thread asks about every edit and command, and its title has only Trek's words. |
| An event widens what a bot may do | The bot's access is read from its own settings. A thread an event started, or a fork of one, is held to Supervised, without the bot's own Allow rules, for as long as it exists, whatever is turned off or given later. No secret is used there unasked, and the bot learns nothing there for later. |
| A source the bot wasn't given | An event is offered only where its bot was given what it reads. That's asked before the reading, after it and before the start; when the grant goes, the event rests. |
| Something edits the bots' file to turn an event on, or to point it somewhere else | What a bot is started by, where that's looked for, what it's asked and how often are on Trek's sealed list (`trek_core::seal::facts`), so the edit waits for the owner, who is shown it in those words. Till then the bot goes on as it was and starts nothing by itself. When it last looked and what matched aren't on the list: they change with each look. Since when things count may only move on: an earlier time waits for the owner too. Nothing is looked for before the list has been read, nor in a second Trek on the same folder. |
| macOS asks the owner something out of nowhere | Reading never has it ask. What's missing is on the page. |
| Work nobody asked for adds up | $5 a day for a bot and $15 for all hold before and after a reading, and stop what an event started when it reaches them. A bot that isn't on the staff has them here too, though its own conversations don't. What it used counts for the day after its switches are off. **Pause staff** and **Pause** stop the looking too. |
| The chief of staff starts work by itself | Nothing here is offered to the staff's lead, and an event asks the staff nothing: it starts one bot's own thread. So no Grok Bot routine runs on one either. |

## Where it is

| | |
| --- | --- |
| Rules, redaction, text, drafts | `crates/trek-core/src/staff/{digest,redact,drafts}.rs` |
| Calls, schedule, sending | `crates/trek-app/src/workspace/staff_digest.rs` |
| The Digest tab and the drafts | `crates/trek-app/src/bots/digest.rs` |
| Events: rules, matching, what the bot is asked | `crates/trek-core/src/bots/events.rs` |
| Events: reading and starting | `crates/trek-app/src/workspace/bot_events.rs` |
| **Starts by itself** in a bot's settings | `crates/trek-app/src/bots/events.rs` |
| Tests | beside each, and `crates/trek-app/tests/{staff_digest,bot_events}.rs` |
