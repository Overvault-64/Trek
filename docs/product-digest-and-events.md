# The product digest, and events that start work

Phases 5 and 6 of [the bot staff](bot-staff-plan.md). Two ways work reaches the staff without the
owner typing it: a digest of how their product is doing, on a schedule, and an event a bot was
told to watch for. Everything here is off until the owner turns it on.

## Phase 5: the product digest

A routine of Trek's own, not a bot. On its schedule (or with **Make one now**) it reads the sources
that are on, writes a short digest and hands it to whoever on the staff has the role
*Marketing & R&D*, as a task over the staff's bus.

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
- The address is Trek's, from a list of places it knows. A draft that answers a post may name it;
  Trek rebuilds that address from its parts and drops anything that isn't a post on that place.
- A draft is shown as plain text. Twenty wait at most, five from one answer.

### The chief of staff's tasks to the marketing lead (decision D13)

Phase 2 already carries them: the chief hands the task to Trek, Trek checks it, the owner allows it,
and the routine gets it as `kind: task` with a signed way back. What was missing was the way back
for a post, which is drafts. The old webhook the two used directly can be turned off; that's done at
grok.com by its owner.

## Phase 6: events that start work

A bot can watch for something and start by itself when it happens. Each is a switch on the bot's
page, off until it's turned on, and reads as a sentence: *When an error in **web** happens more than
**50** times in an hour, do: …*

| Event | Matches when | Read from |
| --- | --- | --- |
| A Sentry issue passes a number | An unresolved issue's count goes over what the owner picked | The Sentry connection, same calls as the digest |
| A recruiter's email | Sender and subject look like one, by rules | Phase 4's mail reading |
| A deadline | It's within 48 hours | Phase 3's calendars, reminders and school feeds |
| A calendar conflict | Two events the owner is going to overlap | Phase 3's calendars |

### What runs where

Matching is ordinary code on this computer. No model runs, and nothing is spent, until something
has matched. Then the bot starts in a thread of its own, with the owner's instruction for that event
and the event itself quoted as data, at the access it has when the owner starts it.

### Threats, and what stops each

| Threat | What stops it |
| --- | --- |
| One event starts work twice | Its id is written down before the bot starts, and kept for longer than the event can match. It's looked up after sleep, a restart and a crash alike. |
| A flood after a week asleep | What matched since becomes one piece of work, and the rest of the hour's goes into the next. What was already there when a switch is turned on doesn't count. |
| An event's words give orders | They're quoted, redacted as the digest is, and the thread asks about every edit and command. |
| An event widens what a bot may do | The bot's access is read from its own settings, never from the event. Everything that always asks still asks. |
| A source the bot wasn't given | An event is offered only where its bot has the grant it reads from, and stops matching when the grant goes. |
| Work nobody asked for adds up | $5 a day for a bot and $15 for all, six Grok Bot runs an hour, two requests a day the chief of staff starts by itself. Pause staff stops the watching too. |

## Where it is

| | |
| --- | --- |
| Rules, redaction, text, drafts | `crates/trek-core/src/staff/{digest,redact,drafts}.rs` |
| Calls, schedule, sending | `crates/trek-app/src/workspace/staff_digest.rs` |
| The Digest tab and the drafts | `crates/trek-app/src/bots/digest.rs` |
| Tests | beside each, and `crates/trek-app/tests/staff_digest.rs` |
