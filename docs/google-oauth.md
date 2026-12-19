# Trek's Google sign-in

Gmail, Calendar, Drive, Docs, Sheets and Slides sign in as **Trek's own Google client**, so
people press "Sign in with Google" and never make a Cloud project. Their own client is the other
choice, under the accounts in Settings › Connections ("New accounts sign in as"), for
organisations that let in only their own apps.

## One sign-in an account

- One sign-in covers every app the account has on: the scopes of those apps together, and
  `openid email`, always, as Google's metadata doesn't list its scopes and an account with no
  address can't be told from another. The scopes are the ones in the catalogue, no others, and
  each app has its own: Docs alone asks for nothing of Drive.
- Each app of each account is still a connection of its own (`gmail`, `gmail-2`…): bots' access,
  switches and approvals are by connection, so grouping changes none of them. They share the
  sign-in through `McpServerConfig::sign_in`, the name it's kept under in the credential store.
  `trek_core::mcp_accounts` has the rules, `crates/trek-app/src/workspace/mcp_accounts.rs` the work.
- What Google gave is read from the token's `scope`. An app left unticked there is off, marked
  `refused`, and offered again; the others work. Nothing ticked, or Cancel: nothing changes.
- An app that was never asked for is simply off. Switching it on goes to Google once, for what the
  account has and that app.
- The same account signed in twice is one account with the newer sign-in. Another account picked
  than the one being signed in again: refused, in words, and nothing changes.
- A new sign-in is kept first, then the settings point at it, and only then is what nothing uses
  any more deleted.
- **Sign-ins from before 0.4.82** (one an app, with no address) aren't made again: Trek asks Google
  whose each is with the permission it has (Gmail's profile, Drive's `about`, the primary calendar;
  Docs, Sheets and Slides came with Drive's then), in the background, and groups them. They move
  to one sign-in the next time the account is signed in to. Until then they hold more than is
  asked for now, and go on working: an app is given by any scope of its own
  (`mcp_accounts::gives`), except the bare list of calendars, which is no Calendar by itself.
- **Removing.** An app that's removed or switched off keeps the account's sign-in. Removing the
  account deletes it on this computer and doesn't revoke it at Google: `oauth2.googleapis.com/revoke`
  ends the whole grant the account gave this client, so another computer's Trek would be signed out
  as well. myaccount.google.com/permissions does that when it's wanted.

## Trek's client or the user's own

- Trek's is used unless the user picks theirs (`OAuthClient::picked`). Picking either keeps the
  other, and accounts already here keep the client they were signed in with: a renewal uses the
  client saved with the sign-in.
- An account signed in to again goes as the client that made its sign-in (`Saved::client_id`),
  whichever is picked for new accounts: it may be the only one that lets it in. One whose client
  was replaced or forgotten goes as a new account does.
- A client made with Google's "Internal" or "personal" setup lets in only its own accounts;
  anyone else gets `403 client_user_mismatch`. The setup's steps and the choice say so in a line.
- Google says that 403 on its own page and never comes back, so Trek can't know. A sign-in that
  waits on the browser or failed therefore offers the other client, where there is one ("Sign in
  as Trek instead", "Use your own client instead"): the wait is given up and the browser opens
  again at once as that one. It's for that sign-in alone; what new accounts go as stays as picked.
  The phone has the same (`other_client` on an account or a sign-in, and the action of that name).

## Before the first sign-in

- Google's servers list their tools to anyone and refuse only the calls, so a connection nobody
  signed in to is kept from agents from the start (`McpServerConfig::needs_sign_in`).
- Any other the catalogue says is signed in to goes to agents until its check, or its sign-in's
  start, finds that it wants one: its vendor may let anyone in. What was found is kept
  (`McpServerConfig::unsigned`), so it holds while the next check is under way and after a
  restart. Nothing is kept of one an older Trek saved, so an update takes none away unasked.
- Its line says "Not signed in yet" with **Sign in** and **Remove**. One whose sign-in ended
  still goes to agents: its calls say to sign in again.

## Google's own question

Google's Workspace servers stop some calls and ask the person themselves, through the app that
made the call: archiving, binning, deleting an event, sending to or inviting anyone new, and more
([Google's page](https://developers.google.com/workspace/guides/mcp-elicitation)). It's the MCP
specification's form elicitation of 2026-07-28. A client that doesn't say it can show one gets
HTTP 400 and -32021, which is all Trek got until 0.4.82.

- **Who is told that Trek can.** `trek_agents::mcp_remote` calls a server as it always did. Only one
  that answers -32021, or whose refusal names the newer protocol, gets the call again in that
  protocol, with `elicitation` in the request's own `_meta`; that's remembered for the server. Any
  other sees no difference. Trek's own reading (tools, checks, events) never says somebody is there.
- **The card** (`server_card.rs`) has the connection and its account, the server's message as plain
  text, and the choices or fields that came, no others. Text, numbers, yes or no, one of several and
  several of several are drawn. Trek refuses, in words, a form it can't draw whole, one that asks
  for a password or key, and one that wants a page opened.
- **The answer is the person's** (`workspace/server_asks.rs`): the card here, or a paired device's
  ([MOBILE.md](MOBILE.md), "What a server asks"). Full access, rules, bots, other threads and tools
  have no way to it. Trek's own approval comes first, as before; both can come for one call.
- **Always allow** is kept at Google, not in Trek. Trek's setting for what a phone may allow holds
  for it too. A yes-or-no field that lasts counts as one, and is never filled in.
- **A yes is for what was read.** Every question has a random id, never used again, so a card left
  up on another device can't answer a later one. It's for the account the card named, too: signed
  in to another while it waited, nothing is sent and the agent is told why.
- **A yes** sends the same call again, to the letter, with Google's `requestState` untouched, once.
  A line that drops after that is told as unsure, never tried again. A question that ran out (Google
  keeps one for 7 days) or a changed call is asked anew.
- **A no**, a closed card, a typed reply, Stop, a deleted thread or a quit: nothing is done, and the
  agent is told so.
- **Waiting** is in nobody's timeout. Claude Code, Codex and Direct wait for as long as it takes.
  An agent that can't be told to wait (those over ACP) hears after 45 seconds that the person is
  being asked; the card stays, and Trek makes the call after the yes and writes to the thread what
  came of it.

Two limits: arguments a tool marks `x-mcp-header` aren't mirrored into headers (none of Google's is),
and a remote server with no sign-in that Trek hands straight to an agent asks through that agent, if
the agent can.

## The client

- Google Cloud project **Trek ADE** (`trek-desktop-app`, number 794610601631), owned by the
  developer account that holds Trek's other cloud setup.
- OAuth client: Desktop app "Trek desktop app". Its id is
  `trek_core::mcp_catalog::GOOGLE_TREK_CLIENT_ID` (public by design).
- Google still wants the Desktop client's "secret" at token exchange, even with PKCE (it is not
  secret for an installed app, per Google's own docs). It is **never in the repo**: release
  builds read the GitHub secret `TREK_GOOGLE_CLIENT_SECRET` at compile time
  (`option_env!`, set in `release.yml` and `release-windows.yml`). A build without it (a source
  build, `cargo run`) has no Trek client and asks for the person's own, as before.
- Sign-in is PKCE S256 with a loopback redirect (`http://127.0.0.1:<port>/callback`) in the
  system browser: `trek_agents::mcp_oauth`.
- Microsoft 365 (Outlook and the rest) needs none of this: Softeria's server signs in with its
  own registered public client by device code.

## Consent screen and verification (state on 16 December 2026)

- Audience: External, **In production, unverified**. Until verification passes, Google shows
  "Google hasn't verified this app" (people choose Advanced, then "Go to Trek") and caps the
  app at **100 users for its lifetime**. One is used (the developer account's own test).
- Branding: verified and published (name "Trek", homepage, privacy and terms on
  trekdesktop.com, domain verified in Search Console through Cloudflare).
- Scopes: the table below, and nothing else. The Data Access page of the project has to list
  exactly what the app asks for, so a change in `mcp_catalog` is a change there too (a test holds
  the catalogue's list still).

## The scopes, and why nothing narrower works

Each of Google's Workspace MCP tools has a page that says which scopes it takes ("Requires one of
the following OAuth scopes", `developers.google.com/workspace/…/reference/mcp/tools_list/<tool>`).
Read on 16 December 2026 for all 72 tools, the smallest set that runs them is:

| App | Scope | Google's class | What needs it, and what the narrower ones can't do |
| --- | --- | --- | --- |
| all | `openid`, `userinfo.email` (asked for as `openid email`) | non-sensitive | Whose account it is, so two are told apart. |
| Gmail | `gmail.modify` | restricted | One scope for reading, drafting, sending, labels, archive and bin. `gmail.readonly` can't draft, send, label or archive; `gmail.compose` can't read the mail that's answered or label it; `gmail.send` only sends; `gmail.labels` edits labels but not which mail has them. Forwarding takes `gmail.modify` or all of `mail.google.com`. |
| Calendar | `calendar.events` | sensitive | Reading, making, moving and deleting events, and finding a free time. `calendar.events.readonly` and the free-busy scopes can't change an event. |
| Calendar | `calendar.calendarlist.readonly` | non-sensitive | Which calendars there are: the one tool `calendar.events` doesn't cover. |
| Drive | `drive.readonly` | restricted | Finding and reading files the user already has. `drive.file` reaches only files made or opened with Trek; `drive.metadata.readonly` reads no contents. |
| Drive | `drive.file` | non-sensitive | Saving a new file, and changing one Trek saved. `drive.readonly` can't, and the next one up is all of `drive`. |
| Docs | `documents` | sensitive | Reading and editing a document the user names. `documents.readonly` can't edit; `drive.file` doesn't reach one they already have. |
| Sheets | `spreadsheets` | sensitive | The same, for a spreadsheet. |
| Slides | `presentations` | sensitive | The same, for a presentation. |

Three things to know:

- Google also has newer Gmail scopes in smaller pieces. For the same tools Trek would have to ask
  for `gmail.messages`, `gmail.drafts`, `gmail.labels` and `gmail.send` together, and that reaches
  further: in the Console's words `gmail.messages` is "Read, update, and permanently delete all
  your emails" (so is `gmail.messages.delete`, which moving to the bin takes). `gmail.modify`
  can't delete for good. Forwarding would still be missing.
- `calendar.events.owned` and `drive.item` are narrower too, and none of the tools takes them.
- One Gmail tool, `create_filter`, takes only `gmail.settings.basic` or `gmail.settings.filters`,
  which Trek has never asked for: Google turns that one down.

Until 0.4.82 Trek asked for `gmail.readonly`, `gmail.compose`, `calendar.events.readonly` and
`calendar.events.freebusy` as well, and for Drive's two with each of Docs, Sheets and Slides.

## What Google still requires

1. **A demo video on YouTube** for the one OAuth client: the whole consent screen with every
   scope readable (and the unverified warning), each scope in full use in Trek, and after each
   write the change in the user's Google account itself. The Data Access form won't save without
   its link.
2. **The privacy policy's Google section live** at trekdesktop.com/privacy/#google-and-microsoft-accounts
   (the Limited Use statement). It deploys with the site from main.
3. For the **restricted** scopes (Gmail, `drive.readonly`): a yearly **CASA** security assessment
   (Tier 2, by an authorised lab) after Google's review, before restricted access is approved.
   Dropping those scopes (Gmail entirely, Drive to `drive.file`) would avoid CASA; sensitive
   scopes alone need only the review.

## Justifications for the form

Each is at most 1,000 characters there. Features chosen: Drive "Drive productivity"; Gmail "Email productivity".

**Sensitive (Calendar, Docs, Sheets, Slides).** Trek is a desktop app where a person works with AI
agents on their own computer. Each Google app is turned on by itself and asks only for its own
scopes; requests go to Google's own Workspace MCP servers. calendar.events: an agent reads the
week and creates, moves and deletes events when the user asks. calendar.events.readonly and
freebusy can't change an event. documents, spreadsheets, presentations: an agent reads and edits
an existing file the user names. The .readonly scopes can't edit, and drive.file doesn't reach
files the user already has. Google's reference lists one of these for every tool used. No Google
data passes through a server of Trek's: tokens stay in the system's credential store, requests go
from the user's computer to Google, and what is read goes to the AI agent the user chose to run.
Trek doesn't use Google data to train AI models.

**Drive.** Trek is a desktop app where a person works with AI agents on their own computer. When
the user turns on Drive, an agent can find and read the files they ask about ("summarise the
design doc in my Drive") through Google's own Drive MCP server. drive.readonly is needed because
these are files the user already has, found by what's in them: drive.file reaches only files made
or opened with Trek, and drive.metadata.readonly reads no contents. New files are saved with
drive.file; the full drive scope is not requested, and Docs, Sheets and Slides no longer ask for
Drive. No Google data passes through a server of Trek's: tokens stay in the system's credential
store, requests go from the user's computer to Google, and what is read goes to the AI agent the
user chose to run. Trek doesn't use Google data to train AI models.

**Gmail.** Trek is a desktop app where a person works with AI agents on their own computer. When
the user turns on Gmail, an agent can find and read mail, draft, send, label, archive and bin it
when asked, through Google's own Gmail MCP server. gmail.modify is now the only Gmail scope.
gmail.readonly can't draft, send or label; gmail.compose can't search mail or label it; gmail.send
only sends; gmail.labels can't label a message. The newer split scopes would need gmail.messages
or gmail.messages.delete, which allow permanent deletion; gmail.modify doesn't. No Google data
passes through a server of Trek's: tokens stay in the system's credential store, requests go from
the user's computer to Google, and what is read goes to the AI agent the user chose to run. Trek
doesn't use Google data to train AI models.
