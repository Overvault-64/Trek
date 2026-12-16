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
- A client made with Google's "Internal" or "personal" setup lets in only its own accounts;
  anyone else gets `403 client_user_mismatch`. The choice says so in a line.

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

Two things to know:

- Google's Gmail pages also name newer, smaller scopes (`gmail.messages`, `gmail.drafts`,
  `gmail.send`…). Put together they'd be the same reach in more boxes to tick, and they leave out
  forwarding.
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

Features chosen: Drive "Drive productivity"; Gmail "Email productivity".

**Sensitive (Calendar, Docs, Sheets, Slides).** Trek is a desktop app (macOS, Windows) where a
person runs AI agents on their own computer. Each Google app is turned on by itself in
Trek's Connections settings, and only its own scopes are asked for. Trek signs the user in and
hands requests to Google's own Workspace MCP servers, so an agent can do what the user asks.
calendar.events: read the week, and create, move and delete events; calendar.events.readonly and
the free-busy scopes can't change one. calendar.calendarlist.readonly: which calendars there are,
which calendar.events doesn't cover. documents, spreadsheets, presentations: read and edit an
existing file the user names; the .readonly ones can't edit, and drive.file doesn't reach files
the user already has. Trek has no server: tokens stay in the system's credential store, requests
go from the user's computer to Google, and what's read goes to the AI agent the user chose to run.

**Drive.** Trek is a desktop app where a person works with AI agents on their own computer. When
the user turns on Google Drive in Trek's Connections settings, an agent can find and read the
files they ask about ("summarise the design doc in my Drive") and save new ones, through Google's
own Drive MCP server. drive.readonly is needed because the user asks about files they already
have, by what's in them: drive.file reaches only files made or opened with Trek, and
drive.metadata.readonly reads no contents. Saving uses drive.file, the narrowest scope that can
create a file; Trek doesn't ask for drive. Docs, Sheets and Slides don't ask for Drive. Trek has
no server: tokens stay in the system's credential store, requests go from the user's computer to
Google, and what's read goes to the AI agent the user chose to run. Trek doesn't use
Google data to train AI models.

**Gmail.** Trek is a desktop app where a person works with AI agents on their own computer. When
the user turns on Gmail in Trek's Connections settings, an agent can do what they ask with their
mail, through Google's own Gmail MCP server: find and read it, draft a reply, send it, label it,
archive it, move it to the bin. gmail.modify is the one scope asked for. gmail.readonly can't
draft, send, label or archive; gmail.compose can't read the message being answered or label it;
gmail.send only sends; gmail.labels can't put a label on a message. Permanent deletion
(mail.google.com) is not asked for. Trek has no server: tokens stay in the system's credential
store, requests go from the user's computer to Google, and what's read goes to the AI agent the
user chose to run. Trek doesn't use Google data to train AI
models.
