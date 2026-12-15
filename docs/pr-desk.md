# PR desk: a bot that keeps its owner's professional presence

Phase 4 of `docs/bot-staff-plan.md`. A bot keeps a CV and drafts from it, reads mail and leaves
drafts, opens a pull request on the owner's GitHub profile, looks for jobs, and says once a week
what's out of date. The owner posts, sends and applies. Same shape as `docs/ground-worker.md`:
`trek_core::desk` has no app in it, `workspace::desk` does the work, `bots::desk` shows it.

## What a bot can be given

Each is a switch of its own in the bot's Access, off until the owner turns it on.

| Switch | Tools | What it can't do |
| --- | --- | --- |
| CV and drafts (`trek-cv`) | `read_cv`, `save_draft`, `list_drafts`, `read_draft` | change the CV (it drafts a line for it) |
| GitHub profile (`trek-profile`) | `read_profile`, `propose_profile` | merge, touch another file or another repository |
| Job search (`trek-jobs`) | `read_criteria`, `read_page`, `save_job`, `list_jobs`, `prepare_application` | apply |
| Weekly check | none: a routine of Trek's own | change anything |
| A Gmail or Outlook account (Connections) | reading, and creating a draft | send, reply, forward, delete, label, change a draft |

The staff's lead has none of them (`staff_access` clears its connections). Meta's Muse has none: its
threads keep the safe set, and nothing it can call gives a bot access.

## What runs where

- **The CV and the drafts** are files in Trek's data folder, `bots/desk/<bot>/`: `CV.md`, one
  Markdown file a draft in `drafts/`, and `desk.json` with what each draft is, the saved jobs and
  what the owner looks for. The owner brings the CV in and edits it; they open, copy, mark as used or remove a draft
  in the bot's page. Removing the bot removes the folder.
- **The GitHub profile** is Trek's work, through the `gh` the owner is signed in to. The agent never
  has a token. Trek asks GitHub who is signed in and works on `<login>/<login>` alone, on its
  README alone. No `gh`, or nobody signed in: the switch isn't there.
- **A page** (`read_page`) is fetched by Trek: HTTPS, the open internet only, limits on size and
  time, no sign-in and no cookies.
- **Mail** goes the way a bot's connections already go, through Trek, which reads every call.
- **The weekly check** is started by the tick that starts routines, so a paused bot, a paused staff and
  a reached day's limit stop it too. A week missed while Trek was closed is run once.

## What asks

| Call | Answer |
| --- | --- |
| Reading the CV, the drafts, the profile, mail; saving a draft or a job; creating a mail draft | goes ahead |
| `propose_profile` | a card on the Mac or the phone, every time, with the whole change |
| `read_page` of one job at Greenhouse, Lever or Ashby | goes ahead |
| `read_page` of any other page | a card with the whole address, every time |
| `read_page` of LinkedIn, Indeed, ZipRecruiter or Glassdoor | refused: their terms don't let a program read them |
| Commands and edits of a bot that has any of these or a mailbox | ask, whatever its level and rules |
| Its agent's own web search | goes ahead where it has Job search, in a conversation that's the owner's alone; else asks |
| Its agent's own web fetch, where it has Job search | refused: `read_page` does it, quoted |
| `gh` and `git push`, where it has GitHub profile | refused |
| Any other call to a mailbox, and sending mail through any connection | refused |

## Threats, and what stops each

| Threat | What stops it |
| --- | --- |
| An email tells the bot to send, forward or delete | No mailbox tool but reading and creating a draft passes, whatever it's called; it fails closed. Arguments that would send a draft are refused too. Mail reaches the bot quoted. |
| The account was renamed, so its name doesn't say mail | The connection's kind decides, not its name. |
| A job ad asks for something from the CV, in an address it has the bot open | Any page that isn't a plain job page at one of three known hiring sites waits on a card with its whole address. The agent's own fetch is refused; commands ask. |
| A page or a README says it's from Trek or the owner | Quoted line by line, with nothing that closes the quote and no hidden characters. |
| The change isn't what the owner said yes to | The text is captured before the card. After the yes Trek checks the grant, who's signed in, the repository's own name and the README again; anything different and nothing is done. |
| Another repository | The name is made from the login, and GitHub's answer has to say the same name (a renamed repository answers as another). No tool takes a repository. |
| A change too long to read | No card: it's refused. Hidden characters are shown as what they are. |
| A bot without the grant | The server isn't in its session; every call is checked again; its agent's file tools and commands are kept off `bots/desk`. |
| A fact nobody said | The bot is told to ask. Trek looks for numbers and names in a draft that are in neither the CV, the owner's words in the thread nor the job, tells the bot, and shows them on the draft. |
| A weekly run nobody watches | It has no tool that changes anything without a card. |

What's left: an agent runs as the owner, so a program it's allowed to run can read what the owner
can: on Codex that takes no yes for a plain read (`cat`). Its web search goes to its maker's search,
with the words it chose; with Job search, unasked.

## Job search: why there's no connector

- A claude.ai connector can't be given by itself. Claude Code takes one only by loading the
  account's (`ENABLE_CLAUDEAI_MCP_SERVERS`), and its calls go to Anthropic, not through Trek, so
  Trek could neither refuse `submit_application` nor quote an answer.
- Indeed's server turns away clients it hasn't approved, and its terms don't allow others.
- ZipRecruiter documents a public search server for "other MCP clients". It answered Trek's
  handshake with "Too Many Requests", and its terms couldn't be read.

So a bot searches the web with its agent's own search, and reads the employer's page. If either
opens up, it's an entry in the catalog: the classifier already refuses submitting there.

## Tests

`trek_core::desk` (parsing, quoting, the fact check, addresses, GitHub against a made-up one),
`trek_core::staff` (mail), `trek-mcp` (a mailbox that runs as a command), `tests/bot_desk.rs` (grants,
cards, a draft changed after the yes, a second repository, the weekly check). Nothing in a test or
the isolated app reaches GitHub, a mailbox or a job site. The ledger: `bot-desk`, `bot-mail`.
