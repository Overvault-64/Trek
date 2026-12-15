# The ground worker: Apple's apps, calendars and school feeds

Phase 3 of [the bot staff](bot-staff-plan.md). A bot can be given the owner's contacts, calendars,
reminders, school deadlines, and a way to send a text. Each is a switch of its own in the bot's
settings, off until the owner turns it on.

## What a bot can be given

| Grant (server name) | What it can do | Where |
| --- | --- | --- |
| `trek-contacts` | Find someone by name, number or email. Never lists everyone, never changes anything. | Mac |
| `trek-calendar` | Read events from the calendars in Apple's Calendar. Adding, changing or deleting one asks. | Mac |
| `trek-reminders` | Read reminders. Adding or changing one asks. | Mac |
| `trek-messages` | Send one text to one person, which asks. It can't read messages. | Mac |
| `trek-school` | Read deadlines and classes from calendar addresses the owner pasted. | Everywhere |

Google and Outlook calendars come through the connections Trek already has (Settings ›
Connections), each account a connection of its own.

An ordinary thread has none of these. Neither does the staff's lead (phase 2 gives it no
connection), nor a thread Meta's Muse holds (it has the safe set, docs/muse.md).

## What runs where

```
agent ── trek-mcp remote trek-calendar ──▶ Trek ──▶ Trek Bots.app (helper) ──▶ EventKit, Contacts,
        (MCP over stdio; knows nothing)    │        one request, then it exits    Messages
                                           └─ the owner's card (Mac or paired phone)
```

- **The agent** talks MCP to `trek-mcp remote <server>`, which passes every call to Trek. It has no
  path to the helper and no permission of its own.
- **Trek** checks the grant, raises the card, checks the grant again after the yes, and hands the
  helper the request it captured before the card went up. Nothing is re-read from the agent.
- **The helper**, `Trek.app/Contents/Helpers/Trek Bots.app`, holds the macOS permissions. Trek
  starts it for one request and it exits when it has answered, so it uses no memory between calls.
- **School feeds** are fetched by Trek itself, on every system. No helper, no permission.

### Why a separate helper

macOS gives a permission to the app *responsible* for a process, and every child inherits it. If
Trek itself were allowed to use Contacts or to control Messages, so would the shell of every thread
in Trek: any agent could run `osascript` and send a text with no card. So the permissions belong to
another app, inside Trek's:

- It's a bundle of its own (`dev.trek.Trek.bots`, shown as **Trek Bots**), with its own usage words
  and entitlements. macOS's prompts say “Trek Bots” and System Settings lists it by that name.
- It starts itself again as its own responsible process (`responsibility_spawnattrs_setdisclaim`,
  as browsers and debuggers do), so what it's allowed isn't Trek's and what Trek is allowed isn't
  its.
- It answers only Trek. Its standard input has to be a socket whose other end was last written by
  its own parent process, and that process (by audit token, so a reused process id doesn't pass)
  has to be `dev.trek.Trek` signed by the same team as the helper. An agent that runs the helper
  from a shell is refused.

The helper is Rust, in `crates/trek-apple`, so CI compiles, lints and tests it like the rest.

A copy of Trek that isn't signed with a team's certificate (a local build) can't prove who it is,
so the helper refuses it, and the settings say so in place of the switches.

### Signing and notarising

`script/bundle.sh` builds the helper and lays out its bundle; `script/lib/sign.sh` signs it before
Trek, with the hardened runtime and only the entitlements it needs (address book, calendars, which
covers reminders, and Apple events). Notarisation covers the whole app as before. Trek's own
entitlements don't change.

## Permissions

| macOS asks | When |
| --- | --- |
| “Trek Bots” would like to access your contacts | The owner presses Allow on that row |
| … full access to your calendar, … your reminders | the same |
| … wants access to control “Messages” | the same |

A bot's call never raises a macOS prompt: without the permission it's told the owner has to allow
it in the bot's settings. If the owner said no before, macOS won't ask again, so the row opens the
right page of System Settings and says what to turn on. Trek never asks for Full Disk Access, and
nothing here reads messages.

## What asks

Every text, invitation and calendar or reminder change waits on a card, **each time**, at every
level, with no “for the session”. It's answered on the Mac or the paired phone, never in a chat
app (D4).

- **A text** shows the number or address it goes to, the name Contacts has for it (looked up by
  Trek, never the bot's word), whether it goes as iMessage or SMS, and the whole text. One person
  at a time. Too long to show whole: refused.
- **A calendar change** shows the event as it is now, read by Trek, and every field that changes.
  If the event is different by the time the owner says yes, nothing happens. When the event has
  other people on it, the card says they may be told.
- **Google and Outlook** go by the same rules: adding, changing, answering or deleting an event is
  asked about, with the event read first where the call only names its id. EventKit can't invite
  people, so invitations only go through these.

## One route per calendar

A Google account is often in Apple's Calendar too. When a bot has both, that account is left out of
`trek-calendar`, and the bot is told which connection to use, so an event isn't read or added
twice. When Trek can't tell whose account a Google or Outlook calendar in Apple's Calendar is, it's
left out.

## School

The owner pastes the calendar address their school's system gives out. It usually has a token in
it, so it's kept in the Keychain, never shown to the bot. Trek fetches it over HTTPS, read-only,
and reminds the owner of what's due a week, two days and the evening before.

No bot hands in, completes or answers graded work. `trek_core::staff` refuses it by name and by
place (schools' systems, and mail addressed to them); it's never a card. See D12.

## Threats, and what stops each

| Threat | What stops it |
| --- | --- |
| An event, contact or feed tells the bot to text someone | Everything read is quoted as from outside, line by line, with nothing in it able to close the quote. Whatever the bot does next, a text is still a card with the real recipient and text. |
| The recipient or text changes after the yes | Trek sends what it captured before the card. The helper gets it from Trek, never from the agent. |
| A contact renamed to look like someone else | The card always shows the number or address as well as the name. |
| Hidden or reversed characters on the card | Shown as visible marks (`trek_core::approval_text`). |
| A bot without the grant | It isn't given the server, and Trek refuses the call by the thread's own bot if one comes. |
| The grant is taken away while the card is up | Checked again after the yes. |
| The lead asks for it, or Muse does | The lead has no connection and can't be given one; a bot it asks needs its own grant and its own card. A thread Muse holds has the safe set. |
| An agent runs the helper itself | The helper checks who's on the other end (above). |
| An agent starts a second Trek on a folder it made up, with a bot and a paired phone of its own to say yes | That Trek is as signed as the owner's, so the helper would answer it. `apple::ask` goes no further unless Trek's data is in the one place it has in the account's home folder, by the system's record of the account and not by `HOME` or `TREK_DATA_DIR` (`paths::owners_own`). A bot's commands that start Trek's executable, open it again, point it at another folder or touch its record of bots or paired phones are refused too, and so is editing those files. That guard reads commands, not what a script in a file does: a bot allowed to run anything without asking could still write them, as any program of the owner's can. |
| An agent scripts Messages from a shell, or clicks in it | A bot's commands that script Messages, Contacts, Calendar or Reminders, read their files or start the helper are refused (`permission_rules::own_apps`); any other `osascript`, Shortcut or Automator workflow of a bot's is asked about. A bot's Computer use can't open, see or list those four apps, the iPhone on the Mac's screen (iPhone Mirroring), FaceTime and Phone, the usual terminals and script runners, Spotlight, or macOS's own questions (`bot_access::KEPT_OFF`), and on a Mac it always works in one window behind, so it never has a picture of the whole screen. A terminal inside another app (an editor's) isn't on that list. Trek itself never holds the Messages permission, so macOS would ask too, naming Trek rather than Trek Bots. The iPhone tool is a grant of its own, for the whole of a phone: a bot given it can do there what the owner can, texts included. |
| A yes from Telegram | These cards are answered on the Mac or phone only. |
| A feed address that points inside the network, or is huge | HTTPS only, no redirect to anything else, no private addresses (by name, and by what the name leads to), a size and time limit. A site it redirects to isn't told the address. |
| A calendar file made to crash or hang Trek | Years from 1900 to 2200 only, checked sums, short lists, one budget of work for the whole file, and every name, note and list of dates cut to a length. |
| A card that shows only an id | A calendar's event is read and shown, or the call is refused. Which event it is, whether other people hear of it and whether it's one time or the whole series come first, where nothing a bot or an event says can push them out of sight. A draft can't be sent by its id, and a send that names nobody says so on its card's first line. |

## Tests

Nothing in the tests or the isolated app touches a real calendar, contact, reminder or message:
they run against a stand-in store (`trek_apple::stand_in`), which a release build doesn't have.
