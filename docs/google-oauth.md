# Trek's Google sign-in

Gmail, Calendar, Drive, Docs, Sheets and Slides sign in as **Trek's own Google client**, so
people press "Sign in with Google" and never make a Cloud project. Their own client is the other
choice, under the accounts in Settings › Connections ("New accounts sign in as"), for
organisations that let in only their own apps.

## One sign-in an account

- One sign-in covers every app the account has on: the scopes of those apps together, and
  `openid email`, always, as Google's metadata doesn't list its scopes and an account with no
  address can't be told from another. The scopes are the ones in the catalogue, no others.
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
  Docs, Sheets and Slides carry Drive's), in the background, and groups them. They move to one
  sign-in the next time the account is signed in to.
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
  signed in to is kept from agents (`McpServerConfig::needs_sign_in`), as is any other the
  catalogue says is signed in to. Its line says "Not signed in yet" with **Sign in** and
  **Remove**. One whose sign-in ended still goes to agents: its calls say to sign in again.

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

## Consent screen and verification (state on 11 December 2026)

- Audience: External, **In production, unverified**. Until verification passes, Google shows
  "Google hasn't verified this app" (people choose Advanced, then "Go to Trek") and caps the
  app at **100 users for its lifetime**. One is used (the developer account's own test).
- Branding: verified and published (name "Trek", homepage, privacy and terms on
  trekdesktop.com, domain verified in Search Console through Cloudflare).
- Scopes: non-sensitive `calendar.calendarlist.readonly`, `calendar.events.freebusy`,
  `drive.file`; sensitive `calendar.events`, `calendar.events.readonly`, `documents`,
  `spreadsheets`, `presentations`; restricted `drive.readonly`, `gmail.readonly`,
  `gmail.compose`, `gmail.modify`.

### What Google still requires

1. **A demo video on YouTube** showing the consent screen (with the unverified warning) and each
   scope in use in Trek, for the one OAuth client. The Data Access form won't save without its
   link, so the submission can't start before it exists.
2. **The privacy policy's Google section live** at trekdesktop.com/privacy/#google-and-microsoft-accounts
   (the Limited Use statement). It deploys with the site from main.
3. For the **restricted** scopes (Gmail, `drive.readonly`): a yearly **CASA** security assessment
   (Tier 2, by an authorised lab) after Google's review, before restricted access is approved.
   Dropping those scopes (Gmail entirely, Drive to `drive.file`) would avoid CASA; sensitive
   scopes alone need only the review.

### Justifications for the form

Features chosen: Drive "Drive productivity"; Gmail "Email productivity".

**Sensitive (Calendar, Docs, Sheets, Slides).** Trek is a desktop app (macOS, Windows) where a
person runs AI coding and work agents on their own computer. When the user connects Google
Calendar, Docs, Sheets or Slides in Trek's Connections settings, Trek signs them in and hands the
token to Google's own Workspace MCP servers, so an agent the user is chatting with can do what
the user asks: read and create calendar events (calendar.events, calendar.events.readonly), and
read and edit the documents, spreadsheets and presentations the user names (documents,
spreadsheets, presentations). Every action is started by the user's request in the chat and
shown to them; nothing runs in the background. Narrower scopes don't cover these tools: the
Workspace MCP servers require these scopes to read and edit existing files the user points to,
not only files Trek created. Tokens stay on the user's computer (system keychain); Trek has no
server that receives Google data.

**Drive.** Trek is a desktop app where a person works with AI agents on their own computer. When
the user connects Google Drive in Trek's Connections settings, Trek signs them in and hands the
token to Google's own Drive MCP server, so an agent the user is chatting with can find and read
the files the user asks about (for example "summarise the design doc in my Drive") and save new
files (drive.file). drive.readonly is needed because the user asks about files they already have,
which Trek didn't create and which a file picker can't offer inside an agent conversation; Trek
never deletes or shares files. Each read is started by the user's request in the chat and shown
to them. Tokens stay on the user's computer (system keychain); Trek has no server that receives
Drive data, and no Google data is used to train AI models.

**Gmail.** Trek is a desktop app where a person works with AI agents on their own computer. When
the user connects Gmail in Trek's Connections settings, Trek signs them in and hands the token to
Google's own Gmail MCP server, so an agent the user is chatting with can do what the user asks:
search and read their mail (gmail.readonly), draft replies for the user to review and send
(gmail.compose), and label or archive messages the user names (gmail.modify). Every action is
started by the user's request in the chat and shown to them; nothing runs in the background, and
nothing is sent without the user. Narrower scopes don't cover reading existing mail or labelling
it. Tokens stay on the user's computer (system keychain); Trek has no server that receives Gmail
data, doesn't keep mail, and no Google data is used to train AI models.
