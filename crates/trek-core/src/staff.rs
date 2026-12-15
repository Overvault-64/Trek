//! What a tool of a connection does, as far as a bot is concerned (docs/bot-staff-plan.md,
//! section 2, "The always-ask list"). A bot's call is read by its tool's name and arguments:
//!
//! - **Read** and **Change** (drafts, labels, files of its own) go ahead at the bot's level.
//! - **Ask**: sending what another person gets, submitting, deleting, spending and changing who
//!   can see or do things wait on the owner's card every time, at every level, never "for the
//!   session" (`Outward`).
//!   A calendar's changes are among them (docs/ground-worker.md).
//! - **Refuse**, whoever asks: anything with mail but reading it and leaving a draft
//!   (docs/pr-desk.md), doing or handing in school work (section 5, decision D12), submitting a job
//!   application (D7: a bot prepares it, the owner submits it) and any change on LinkedIn (D6:
//!   bots draft, the owner posts).
//! - **Unknown**: a name Trek can't read is blocked until it's classified. It fails closed: a
//!   wrong guess costs a question or a refusal the owner can see, never a message sent.
//!
//! Trek's own tool servers (`trek-browser`, `trek-app-store-connect`…) aren't read here: each
//! has its own guard (a form sent elsewhere, an App Store release), and a bot only has the ones
//! it was given.

use serde_json::Value;

pub mod bus;
pub mod trail;

/// What a bot's call does to the world outside, where it has to ask every time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Outward {
    /// Something another person gets: email, a text, a post, a comment, an invite.
    Send,
    /// Hands something in or makes it final: an application, a merge, a release, a signature.
    Submit,
    /// Deletes, trashes, revokes, cancels: what can't simply be taken back.
    Delete,
    /// Spends money, or sets a price or an offer.
    Spend,
    /// Changes who can see or do things: sharing, access, members, roles.
    Share,
    /// Changes the owner's calendar or reminders (docs/ground-worker.md). With other people on
    /// the event it can reach them too.
    Calendar,
}

impl Outward {
    pub const ALL: [Outward; 6] = [
        Outward::Send,
        Outward::Submit,
        Outward::Delete,
        Outward::Spend,
        Outward::Share,
        Outward::Calendar,
    ];

    /// What it does, for the card's title ("Maple wants to send something").
    pub fn doing(self) -> &'static str {
        match self {
            Outward::Send => "send something another person gets",
            Outward::Submit => "submit or make something final",
            Outward::Delete => "delete something",
            Outward::Spend => "spend money",
            Outward::Share => "change who can see or do things",
            Outward::Calendar => "change your calendar",
        }
    }

    /// One word, for lists ("Sends, submits, deletes…").
    pub fn label(self) -> &'static str {
        match self {
            Outward::Send => "Send",
            Outward::Submit => "Submit",
            Outward::Delete => "Delete",
            Outward::Spend => "Spend",
            Outward::Share => "Share",
            Outward::Calendar => "Calendar",
        }
    }

    /// Whether its card is answered on the Mac or the paired phone alone, never in a chat app
    /// (docs/bot-staff-plan.md, D4): what goes out in the owner's name, and what's on their
    /// calendar, where a change can be an invitation.
    pub fn mac_and_phone_only(self) -> bool {
        matches!(self, Outward::Send | Outward::Calendar)
    }
}

/// What one tool call does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// Reads, searches, lists.
    Read,
    /// Changes something of the owner's that stays with them (a draft, a label, a file).
    Change,
    /// Reaches outside: the owner's card, every time.
    Ask(Outward),
    /// Never, whoever asks: the reason.
    Refuse(&'static str),
    /// Trek can't tell what it does: blocked until classified.
    Unknown,
}

impl Class {
    /// Whether a bot may call it without asking (at its level).
    pub fn passes(self) -> bool {
        matches!(self, Class::Read | Class::Change)
    }

    /// Whether a bot is offered it at all (it's in the tool list it sees).
    pub fn offered(self) -> bool {
        !matches!(self, Class::Refuse(_) | Class::Unknown)
    }
}

/// Why school work is never handed in by a bot.
pub const SCHOOL: &str = "Bots never hand in school work: assignments, quizzes, exams and graded posts are the owner's to submit.";

/// Why a bot never submits a job application (decision D7).
pub const JOBS: &str =
    "Bots never submit a job application: a bot prepares it, and the owner submits it.";

/// Why a bot changes nothing on LinkedIn (decision D6).
pub const LINKEDIN: &str = "Bots don't change anything on LinkedIn: they draft, and the owner posts, edits and messages there.";

/// Job boards and hiring systems, where handing something in is applying.
const JOB_BOARDS: &[&str] = &[
    "ziprecruiter",
    "indeed",
    "linkedin",
    "glassdoor",
    "greenhouse",
    "lever",
    "workday",
    "wellfound",
    "monster",
    "dice",
    "handshake",
];

/// Words that name an application for a job.
const JOB_WORDS: &[&str] = &[
    "job",
    "jobs",
    "application",
    "applications",
    "position",
    "candidacy",
];

/// Why a bot does nothing with mail but read it and leave a draft (docs/pr-desk.md).
pub const MAIL: &str = "Bots read mail and write drafts, nothing more: sending, replying, forwarding, filing and deleting are the owner's. Leave a new draft for them instead.";

/// Mailboxes and services that send mail, by name. A listed connection's kind counts as its
/// name, so one the owner renamed is still known.
const MAILBOXES: &[&str] = &[
    "gmail",
    "outlook",
    "hotmail",
    "mail",
    "email",
    "imap",
    "smtp",
    "inbox",
    "mailbox",
    "fastmail",
    "protonmail",
    "icloudmail",
    "sendgrid",
    "mailgun",
    "mailchimp",
    "postmark",
    "resend",
    "superhuman",
];

/// Words of a tool that's about mail, on a connection that holds more than that (Outlook's
/// calendar and contacts).
const MAIL_WORDS: &[&str] = &[
    "mail",
    "mails",
    "email",
    "emails",
    "gmail",
    "inbox",
    "mailbox",
    "message",
    "messages",
    "thread",
    "threads",
    "draft",
    "drafts",
    "folder",
    "folders",
    "label",
    "labels",
    "filter",
    "filters",
    "rule",
    "rules",
    "attachment",
    "attachments",
    "vacation",
    "signature",
];

/// What creates a draft, and what a tool that does may not have in its name besides.
const DRAFTS: &[&str] = &[
    "create", "new", "add", "save", "write", "compose", "make", "draft",
];
const NOT_A_DRAFT: &[&str] = &[
    "send",
    "sends",
    "sending",
    "sent",
    "forward",
    "forwards",
    "deliver",
    "dispatch",
    "schedule",
    "scheduled",
    "delete",
    "trash",
    "remove",
    "discard",
    "archive",
    "update",
    "edit",
    "modify",
    "replace",
    "move",
    "mark",
    "submit",
    "publish",
    "post",
    "share",
    "queue",
    "release",
    "rule",
    "rules",
    "filter",
    "filters",
];

/// What Trek says when it can't tell what a tool does.
pub fn unknown_words(tool: &str) -> String {
    format!(
        "Trek can't tell what {tool} does, so bots can't use it until it's classified. Ask the owner to do it, or to use it themselves."
    )
}

const READ: &[&str] = &[
    "get",
    "list",
    "search",
    "read",
    "find",
    "fetch",
    "query",
    "describe",
    "lookup",
    "look",
    "view",
    "show",
    "whoami",
    "status",
    "download",
    "inspect",
    "check",
    "count",
    "browse",
    "preview",
    "explain",
    "analyze",
    "analyse",
    "summarize",
    "summarise",
    "suggest",
    "estimate",
    "export",
    "help",
    "info",
    "me",
    "watch",
    "render",
    "diff",
    "compare",
    "validate",
    "test",
    "ping",
    "poll",
    "wait",
];

const CHANGE: &[&str] = &[
    "create",
    "update",
    "edit",
    "set",
    "add",
    "write",
    "upload",
    "label",
    "unlabel",
    "mark",
    "unmark",
    "move",
    "copy",
    "rename",
    "insert",
    "append",
    "draft",
    "save",
    "apply",
    "attach",
    "generate",
    "import",
    "duplicate",
    "pin",
    "unpin",
    "tag",
    "untag",
    "assign",
    "unassign",
    "link",
    "unlink",
    "enable",
    "disable",
    "toggle",
    "reorder",
    "resize",
    "modify",
    "patch",
    "put",
    "replace",
    "clear",
    "untrash",
    "restore",
    "prepare",
    "resolve",
    "reopen",
    "close",
    "complete",
    "uncomplete",
    "fork",
    "push",
    "branch",
    "convert",
    "format",
    "translate",
    "make",
    "new",
    "init",
    "start",
    "stop",
    "pause",
    "resume",
    "refresh",
    "sync",
    "schedule",
    "snooze",
    "dismiss",
    "store",
    "remember",
    "note",
    "rate",
    "separate",
];

const SEND: &[&str] = &[
    "send",
    "forward",
    "reply",
    "post",
    "publish",
    "tweet",
    "retweet",
    "repost",
    "comment",
    "dm",
    "invite",
    "notify",
    "email",
    "mail",
    "broadcast",
    "announce",
    "respond",
    "like",
    "unlike",
    "follow",
    "unfollow",
    "star",
    "unstar",
    "upvote",
    "downvote",
    "vote",
    "react",
    "request",
    "message",
    "text",
    "rsvp",
    "mention",
];

const SUBMIT: &[&str] = &[
    "submit", "merge", "release", "deploy", "approve", "confirm", "sign", "accept", "finalize",
    "finalise", "promote", "enroll", "enrol", "register", "signup", "launch", "ship", "turn_in",
    "hand_in",
];

const DELETE: &[&str] = &[
    "delete",
    "trash",
    "remove",
    "archive",
    "revoke",
    "expire",
    "unsubscribe",
    "destroy",
    "drop",
    "purge",
    "erase",
    "wipe",
    "cancel",
    "deactivate",
    "disconnect",
    "leave",
    "kick",
    "ban",
    "block",
    "reset",
    "discard",
    "rollback",
    "uninstall",
    "unpublish",
    "decline",
    "reject",
];

const SPEND: &[&str] = &[
    "buy",
    "purchase",
    "pay",
    "checkout",
    "order",
    "subscribe",
    "charge",
    "refund",
    "transfer",
    "payout",
    "donate",
    "tip",
    "bid",
    "book",
    "reserve",
    "claim",
    "redeem",
    "lock",
];

const SHARE: &[&str] = &[
    "share",
    "unshare",
    "grant",
    "connect",
    "authorize",
    "authorise",
    "transfer_ownership",
];

/// Nouns that make a change one that has to ask.
const SPEND_NOUNS: &[&str] = &[
    "price",
    "prices",
    "pricing",
    "offer",
    "offers",
    "purchase",
    "purchases",
    "payment",
    "payments",
    "invoice",
    "invoices",
    "billing",
    "order",
    "orders",
    "charge",
    "credit",
    "credits",
    "trial",
    "budget",
    "ad",
    "ads",
    "subscription",
    "subscriptions",
    "plan",
    "card",
];
const SHARE_NOUNS: &[&str] = &[
    "permission",
    "permissions",
    "sharing",
    "access",
    "collaborator",
    "collaborators",
    "member",
    "members",
    "role",
    "roles",
    "visibility",
    "team",
    "teams",
    "acl",
    "owner",
    "owners",
    "admin",
    "admins",
    "tester",
    "testers",
];
const SEND_NOUNS: &[&str] = &[
    "comment",
    "comments",
    "post",
    "posts",
    "reply",
    "replies",
    "response",
    "responses",
    "review",
    "reviews",
    "tweet",
    "tweets",
    "invitation",
    "invitations",
    "invite",
    "invites",
    "notification",
    "notifications",
    "profile",
    "resume",
    "cv",
    "dm",
    "dms",
    // What others read once it's made: an issue on a public repository, a message in a channel
    // or a chat, a discussion, a repository or a gist of the owner's.
    "issue",
    "issues",
    "message",
    "messages",
    "chat",
    "chats",
    "discussion",
    "discussions",
    "repository",
    "repositories",
    "repo",
    "gist",
    "gists",
];
/// Verbs that only file what the owner already has (a message marked, labelled, moved or taken
/// out of the trash): a noun above doesn't make them reach anyone.
const FILING: &[&str] = &[
    "mark", "unmark", "untrash", "restore", "move", "label", "unlabel", "tag", "untag", "snooze",
];
/// A change that keeps something the owner's own, whatever else is in its name.
const OWN_NOUNS: &[&str] = &[
    "draft", "drafts", "label", "labels", "note", "notes", "memory",
];

/// Schools' systems: what a bot may read there, it never submits.
const SCHOOL_SYSTEMS: &[&str] = &[
    "canvas",
    "instructure",
    "blackboard",
    "moodle",
    "brightspace",
    "d2l",
    "gradescope",
    "schoology",
    "classroom",
    "turnitin",
    "lms",
    "edmodo",
    "sakai",
    "powerschool",
];
const SCHOOL_WORK: &[&str] = &[
    "assignment",
    "assignments",
    "homework",
    "quiz",
    "quizzes",
    "exam",
    "exams",
    "coursework",
    "essay",
    "essays",
    "submission",
    "submissions",
    "discussion",
    "discussions",
];
/// School work that's graded, by name: doing it is never a bot's, wherever it is.
const GRADED: &[&str] = &[
    "assignment",
    "assignments",
    "homework",
    "quiz",
    "quizzes",
    "exam",
    "exams",
    "coursework",
];
/// What does a piece of graded work for someone.
const DO_WORK: &[&str] = &[
    "complete", "finish", "solve", "answer", "take", "attempt", "do", "turn", "hand",
];
/// What hands work in on a school's system: sending or submitting, and putting a file there.
const HAND_IN: &[&str] = &[
    "upload", "attach", "turn", "hand", "answer", "take", "attempt",
];

/// Arguments that name who else gets something: a change with any of them sends.
const RECIPIENT_KEYS: &[&str] = &[
    "to",
    "cc",
    "bcc",
    "recipient",
    "recipients",
    "attendees",
    "attendee",
    "invitees",
    "guests",
    "participants",
    "emails",
    "email_addresses",
    "phone",
    "phone_number",
    "chat_id",
    "send_updates",
    "sendupdates",
    "notify",
    "channel",
    "channel_id",
    "channels",
];
/// Words that name other people in an argument however it's spelled (`attendeeEmails`,
/// `addedAttendees`, `toRecipients`).
const RECIPIENT_WORDS: &[&str] = &[
    "attendee",
    "attendees",
    "recipient",
    "recipients",
    "invitee",
    "invitees",
    "guest",
    "guests",
    "participant",
    "participants",
    "cc",
    "bcc",
];

/// What's on a calendar.
const CALENDAR_NOUNS: &[&str] = &[
    "calendar",
    "calendars",
    "event",
    "events",
    "meeting",
    "meetings",
    "appointment",
    "appointments",
];

/// Whether `tool` of connection `server` is about a calendar: what it finds is other people's
/// words as often as the owner's, and changing it is asked about.
pub fn is_calendar(server: &str, tool: &str) -> bool {
    squashed(server).contains("calendar") || any(&words(tool), CALENDAR_NOUNS)
}

/// The words of a name: `submit_application`, `send-message`, `createDraft`, `iap.update`.
pub fn words(name: &str) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    let mut prev_lower = false;
    for c in name.chars() {
        if !c.is_alphanumeric() {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            prev_lower = false;
            continue;
        }
        if c.is_uppercase() && prev_lower && !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
        prev_lower = c.is_lowercase() || c.is_ascii_digit();
        cur.extend(c.to_lowercase());
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn any(words: &[String], set: &[&str]) -> bool {
    words.iter().any(|w| set.contains(&w.as_str()))
}

/// Whether `w` (or two words together, `turn_in`) is in `set`.
fn verb_at(words: &[String], i: usize, set: &[&str]) -> bool {
    set.contains(&words[i].as_str())
        || words
            .get(i + 1)
            .is_some_and(|next| set.contains(&format!("{}_{next}", words[i]).as_str()))
}

/// Whether the arguments name someone else who'd get something, at any depth (`{"event":
/// {"attendees": [..]}}`, a batch of messages).
pub fn names_recipients(input: &Value) -> bool {
    names_recipients_within(input, 0)
}

fn names_recipients_within(input: &Value, depth: usize) -> bool {
    // Deeper than any real call nests; past it, assume it does name someone.
    if depth > 64 {
        return true;
    }
    match input {
        Value::Object(map) => map.iter().any(|(k, v)| {
            let named = names_people(k)
                && match v {
                    Value::Null => false,
                    Value::Bool(b) => *b,
                    Value::String(s) => !s.trim().is_empty() && s != "none",
                    Value::Array(a) => !a.is_empty(),
                    Value::Object(o) => !o.is_empty(),
                    Value::Number(_) => true,
                };
            named || names_recipients_within(v, depth + 1)
        }),
        Value::Array(items) => items.iter().any(|v| names_recipients_within(v, depth + 1)),
        _ => false,
    }
}

/// Whether an argument called `key` says who else gets something.
pub fn names_people(key: &str) -> bool {
    RECIPIENT_KEYS.contains(&key.to_ascii_lowercase().as_str()) || any(&words(key), RECIPIENT_WORDS)
}

/// Why a bot never sends anything to a mailbox at `host`: a school's system takes work by mail
/// too.
pub fn mail_refusal(host: &str) -> Option<&'static str> {
    names_any(host, SCHOOL_SYSTEMS).then_some(SCHOOL)
}

/// Whether the arguments name a mailbox of a school's system among who gets it.
fn mails_school(input: &Value, named: bool, depth: usize) -> bool {
    if depth > 64 {
        return true;
    }
    match input {
        Value::String(s) if named => s
            .split(|c: char| !(c.is_alphanumeric() || matches!(c, '@' | '.' | '-' | '_' | '+')))
            .filter_map(|w| w.rsplit_once('@'))
            .any(|(_, host)| mail_refusal(host).is_some()),
        Value::Array(items) => items.iter().any(|v| mails_school(v, named, depth + 1)),
        Value::Object(map) => map
            .iter()
            .any(|(k, v)| mails_school(v, named || names_people(k), depth + 1)),
        _ => false,
    }
}

/// `name` in lower case with everything but letters and digits taken out: `claude_ai_LinkedIn`
/// is `claudeailinkedin`.
fn squashed(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Whether `name` names one of `set`, however it's written: a long name anywhere in it
/// (`LinkedIn`, `claude_ai_ZipRecruiter`, `myworkdayjobs`), a short one (`lever`, `dice`) only
/// as a word of its own, so it isn't found inside another.
fn names_any(name: &str, set: &[&str]) -> bool {
    let (whole, w) = (squashed(name), words(name));
    set.iter().any(|s| match s.len() >= 6 {
        true => whole.contains(s),
        false => w.iter().any(|x| x == s),
    })
}

/// Why a bot never submits anything on the site at `host` (a page's host): LinkedIn, a job
/// board or a school's system. `None`: nothing about the site itself.
pub fn site_refusal(host: &str) -> Option<&'static str> {
    if names_any(host, &["linkedin"]) {
        Some(LINKEDIN)
    } else if names_any(host, JOB_BOARDS) {
        Some(JOBS)
    } else if names_any(host, SCHOOL_SYSTEMS) {
        Some(SCHOOL)
    } else {
        None
    }
}

/// Whether connection `server`, a listed integration of kind `kind` or none, is a mailbox or
/// sends mail.
pub fn is_mailbox(server: &str, kind: Option<&str>) -> bool {
    names_any(server, MAILBOXES) || kind.is_some_and(|k| names_any(k, MAILBOXES))
}

/// Whether what `tool` of that connection answers is other people's words, so it reaches a bot
/// as a quote: a calendar's, mail, and what job boards and LinkedIn say.
pub fn others_words(server: &str, kind: Option<&str>, tool: &str) -> bool {
    is_calendar(server, tool)
        || is_mailbox(server, kind)
        || names_any(server, JOB_BOARDS)
        || kind.is_some_and(|k| names_any(k, JOB_BOARDS))
        || any(
            &words(tool),
            &["mail", "email", "emails", "inbox", "job", "jobs"],
        )
}

/// What a mailbox's tool does, where `class` is what its name says anywhere: reading, and
/// leaving a new draft. Anything else is the owner's, however it's named.
fn mail_class(w: &[String], class: Class, input: &Value) -> Class {
    // Words that are also what's read ("get_label", "list_drafts").
    const NOUNS: &[&str] = &[
        "label", "draft", "note", "format", "link", "tag", "message", "text", "mail", "email",
    ];
    let does = |set: &[&str]| {
        w.iter()
            .any(|x| set.contains(&x.as_str()) && !NOUNS.contains(&x.as_str()))
    };
    if class == Class::Read && !does(CHANGE) && !does(SEND) && !does(SUBMIT) && !does(DELETE) {
        return Class::Read;
    }
    let drafts = any(w, &["draft", "drafts"])
        && w.first().is_some_and(|v| DRAFTS.contains(&v.as_str()))
        && !any(w, NOT_A_DRAFT);
    match drafts && !asks_to_send(input, 0) {
        true => Class::Change,
        false => Class::Refuse(MAIL),
    }
}

/// Whether a draft's arguments, at any depth, ask for it to go out or for something to go
/// (`send: true`, `scheduledTime`, `deleteOriginal`).
fn asks_to_send(input: &Value, depth: usize) -> bool {
    if depth > 64 {
        return true;
    }
    match input {
        Value::Object(map) => map.iter().any(|(k, v)| {
            let says = any(
                &words(k),
                &[
                    "send",
                    "sending",
                    "autosend",
                    "schedule",
                    "scheduled",
                    "deliver",
                    "delivery",
                    "forward",
                    "delete",
                    "trash",
                    "archive",
                ],
            );
            let off = matches!(v, Value::Null | Value::Bool(false))
                || v.as_str().is_some_and(|s| matches!(s.trim(), "" | "false"));
            says && !off || asks_to_send(v, depth + 1)
        }),
        Value::Array(items) => items.iter().any(|v| asks_to_send(v, depth + 1)),
        _ => false,
    }
}

/// What `tool` of connection `server` does, called with `input`.
pub fn classify(server: &str, tool: &str, input: &Value) -> Class {
    classify_of(server, None, tool, input)
}

/// [`classify`], for a connection that's a listed integration of kind `kind`
/// (`crate::mcp_catalog::Entry::id`): what it is holds whatever the owner named it.
pub fn classify_of(server: &str, kind: Option<&str>, tool: &str, input: &Value) -> Class {
    let class = classify_named(server, tool, input);
    let class = match kind {
        Some(k) if !names_any(server, &[k]) => stricter(class, classify_named(k, tool, input)),
        _ => class,
    };
    if let Class::Refuse(_) = class {
        return class;
    }
    let w = words(tool);
    // A mailbox's calendar and contacts keep their own rules.
    let other =
        (any(&w, CALENDAR_NOUNS) || any(&w, &["contact", "contacts"])) && !any(&w, MAIL_WORDS);
    if is_mailbox(server, kind) && !other {
        return mail_class(&w, class, input);
    }
    // Mail sent from anywhere else is mail sent.
    if class == Class::Ask(Outward::Send)
        && any(&w, &["mail", "mails", "email", "emails", "gmail", "smtp"])
    {
        return Class::Refuse(MAIL);
    }
    class
}

/// The more careful of two readings of one tool.
fn stricter(a: Class, b: Class) -> Class {
    let rank = |c: &Class| match c {
        Class::Read => 0,
        Class::Change => 1,
        Class::Ask(Outward::Send | Outward::Calendar) => 3,
        Class::Ask(_) => 2,
        Class::Unknown => 4,
        Class::Refuse(_) => 5,
    };
    match rank(&b) > rank(&a) {
        true => b,
        false => a,
    }
}

/// [`classify_of`], by the connection's name alone and before what holds for mail.
fn classify_named(server: &str, tool: &str, input: &Value) -> Class {
    let w = words(tool);
    let server_words = words(server);
    let mut class = classify_words(&w, &server_words, input);
    // A database's query that does more than read waits on the owner's card.
    if class.passes()
        && let Some(sql) = sql_of(&w, input)
        && let Some(kind) = sql_changes(&sql)
    {
        class = Class::Ask(kind);
    }
    // A calendar: every change to it is asked about, and answering an invitation, having other
    // people on an event or sharing the calendar reaches them.
    if is_calendar(server, tool)
        && let Class::Change | Class::Ask(_) = class
    {
        let answers = any(
            &w,
            &["accept", "decline", "tentative", "tentatively", "respond"],
        );
        let sends = matches!(class, Class::Ask(Outward::Send | Outward::Share))
            || answers
            || names_recipients(input);
        class = Class::Ask(match sends {
            true => Outward::Send,
            false => Outward::Calendar,
        });
    }
    // Mail to a school's system is handing something in, and a draft of it is the same on its way.
    if let Class::Change | Class::Ask(_) = class
        && mails_school(input, false, 0)
    {
        return Class::Refuse(SCHOOL);
    }
    // LinkedIn is the owner's own voice: reading is all a bot does there.
    if names_any(server, &["linkedin"]) || names_any(tool, &["linkedin"]) {
        return match class {
            Class::Read => Class::Read,
            Class::Refuse(why) => Class::Refuse(why),
            _ => Class::Refuse(LINKEDIN),
        };
    }
    // Handing in an application: on a job board, or by name anywhere.
    if class == Class::Ask(Outward::Submit) && (names_any(server, JOB_BOARDS) || any(&w, JOB_WORDS))
    {
        return Class::Refuse(JOBS);
    }
    class
}

/// The SQL a database tool (`d1_database_query`, `execute_sql`) is called with, if it's one:
/// its `sql` or `statement` argument, or a `query` that starts as SQL does.
fn sql_of(w: &[String], input: &Value) -> Option<String> {
    let tool_sql = any(w, &["sql", "sqlite", "postgres", "mysql"]);
    if !tool_sql
        && !any(
            w,
            &[
                "query", "queries", "execute", "exec", "run", "database", "db",
            ],
        )
    {
        return None;
    }
    let text = |v: &Value| match v {
        Value::String(s) => Some(s.clone()),
        Value::Array(a) => Some(
            a.iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(";"),
        ),
        _ => None,
    };
    let map = input.as_object()?;
    for key in ["sql", "statement", "statements"] {
        if let Some(sql) = map.get(key).and_then(text) {
            return Some(sql);
        }
    }
    let query = map.get("query").and_then(text)?;
    let first = query
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    const SQL_START: &[&str] = &[
        "select", "insert", "update", "delete", "drop", "create", "alter", "truncate", "replace",
        "merge", "upsert", "grant", "revoke", "with", "pragma", "show", "explain", "attach",
        "detach", "vacuum", "copy", "call", "exec", "execute", "set", "begin", "commit", "do",
        "rename", "comment", "lock", "reindex", "analyze", "refresh", "load", "import",
    ];
    (tool_sql || SQL_START.contains(&first.trim_start_matches('('))).then_some(query)
}

/// What SQL `sql` does beyond reading, if it does: only statements that start with SELECT,
/// SHOW, EXPLAIN or PRAGMA (reading a setting, not setting one) are plainly reads.
fn sql_changes(sql: &str) -> Option<Outward> {
    let mut kind = None;
    for statement in sql.split(';') {
        let s = statement.trim().to_ascii_lowercase();
        let first = s.split_whitespace().next().unwrap_or_default();
        let reads = match first {
            "" => true,
            "select" => !s.split_whitespace().any(|w| w == "into"),
            "show" => true,
            "explain" => !s
                .split_whitespace()
                .any(|w| w == "analyze" || w == "analyse"),
            "pragma" => !s.contains('='),
            _ => false,
        };
        if reads {
            continue;
        }
        let deletes = s.split_whitespace().any(|w| {
            matches!(
                w,
                "delete" | "drop" | "truncate" | "alter" | "replace" | "revoke"
            )
        });
        if deletes {
            return Some(Outward::Delete);
        }
        kind = Some(Outward::Submit);
    }
    kind
}

fn classify_words(w: &[String], server_words: &[String], input: &Value) -> Class {
    let w = w.to_vec();
    // Handing in school work: never, on a school's system or by name anywhere. Reading what's
    // due is the point, so a name that reads first is a read.
    if hands_in_school_work(&w, server_words) {
        return Class::Refuse(SCHOOL);
    }
    // The first word that's a verb decides; nouns can make a change one that asks.
    for i in 0..w.len() {
        let kind = if verb_at(&w, i, SEND) {
            Some(Outward::Send)
        } else if verb_at(&w, i, SUBMIT) {
            Some(Outward::Submit)
        } else if verb_at(&w, i, DELETE) {
            Some(Outward::Delete)
        } else if verb_at(&w, i, SPEND) {
            Some(Outward::Spend)
        } else if verb_at(&w, i, SHARE) {
            Some(Outward::Share)
        } else {
            None
        };
        // Some verbs depend on what they act on.
        match w[i].as_str() {
            // Merging designs or branches of one's own is a change; a pull request goes live,
            // and merging contacts loses one.
            "merge" if any(&w, &["contact", "contacts"]) => return Class::Ask(Outward::Delete),
            "merge" if !any(&w, &["pull", "pr", "request", "requests", "branch"]) => {
                return change(&w, &w[i], input);
            }
            // Applying a label is a change; applying for a job is handing something in.
            "apply" if any(&w, &["job", "jobs", "application", "position"]) => {
                return Class::Ask(Outward::Submit);
            }
            "apply" => return change(&w, "apply", input),
            // Text and message as a noun ("get_message", "mark_message_spam") aren't verbs.
            "message" | "text" | "mail" | "email" | "post" | "comment" | "request" if i > 0 => {
                continue;
            }
            // Ordering a list, starting a trial or a plan.
            "order" if any(&w, &["by", "list", "items", "reorder"]) => continue,
            "lock" if !any(&w, SPEND_NOUNS) => return change(&w, "lock", input),
            "start" if any(&w, &["trial"]) => return Class::Ask(Outward::Spend),
            "connect" if any(&w, &["status"]) => continue,
            "remove" if w.get(i + 1).is_some_and(|n| n == "background") => return Class::Change,
            "test" if i > 0 => continue,
            _ => {}
        }
        if let Some(kind) = kind {
            return Class::Ask(kind);
        }
        if READ.contains(&w[i].as_str()) {
            return Class::Read;
        }
        if verb_at(&w, i, CHANGE) {
            return change(&w, &w[i], input);
        }
    }
    Class::Unknown
}

/// Whether the name hands school work in: on a school's system, any act that sends, submits or
/// puts work there; anywhere else, one that sends or submits something named as school work.
fn hands_in_school_work(w: &[String], server: &[String]) -> bool {
    let school = any(server, SCHOOL_SYSTEMS) || any(w, SCHOOL_SYSTEMS);
    for i in 0..w.len() {
        if READ.contains(&w[i].as_str()) {
            return false;
        }
        let sends = verb_at(w, i, SUBMIT) || verb_at(w, i, SEND);
        if sends && (school || any(w, SCHOOL_WORK)) {
            return true;
        }
        if DO_WORK.contains(&w[i].as_str()) && any(w, GRADED) {
            return true;
        }
        if school
            && (HAND_IN.contains(&w[i].as_str()) || (verb_at(w, i, CHANGE) && any(w, SCHOOL_WORK)))
        {
            return true;
        }
    }
    false
}

/// A change (by `verb`), unless what it acts on or whom it names makes it reach outside.
fn change(w: &[String], verb: &str, input: &Value) -> Class {
    if any(w, OWN_NOUNS) {
        return Class::Change;
    }
    if any(w, SPEND_NOUNS) {
        return Class::Ask(Outward::Spend);
    }
    if any(w, SHARE_NOUNS) {
        return Class::Ask(Outward::Share);
    }
    // Filing a message of the owner's (marking it, moving it) sends it to no one.
    let filing = FILING.contains(&verb);
    if (!filing && any(w, SEND_NOUNS)) || names_recipients(input) {
        return Class::Ask(Outward::Send);
    }
    Class::Change
}

/// A tool's name as an agent calls it (`mcp__claude_ai_Gmail__send_message`): its server and
/// its own name. `None`: not a connection's tool.
pub fn split_tool(name: &str) -> Option<(&str, &str)> {
    let rest = name.strip_prefix("mcp__")?;
    rest.split_once("__")
}

/// A server's name as agents spell it in tool names (Claude Code keeps letters, digits, `_`
/// and `-`): what a grant is compared by.
pub fn tool_spelling(server: &str) -> String {
    server
        .chars()
        .map(|c| match c {
            c if c.is_ascii_alphanumeric() || c == '_' || c == '-' => c,
            _ => '_',
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn c(server: &str, tool: &str) -> Class {
        classify(server, tool, &json!({}))
    }

    #[test]
    fn words_split_every_way_names_are_written() {
        assert_eq!(words("submit_application"), ["submit", "application"]);
        assert_eq!(words("comment-on-design"), ["comment", "on", "design"]);
        assert_eq!(words("createDraft"), ["create", "draft"]);
        assert_eq!(words("iap.update"), ["iap", "update"]);
    }

    #[test]
    fn the_owners_connectors_send_submit_and_delete_behind_the_card() {
        use Outward::*;
        let cases = [
            ("slack", "send_message", Class::Ask(Send)),
            ("slack", "reply", Class::Ask(Send)),
            ("notes", "trash_note", Class::Ask(Delete)),
            (
                "claude_ai_Google_Calendar",
                "create_event",
                Class::Ask(Calendar),
            ),
            (
                "claude_ai_Google_Calendar",
                "delete_event",
                Class::Ask(Calendar),
            ),
            ("outlook", "update-calendar-event", Class::Ask(Calendar)),
            (
                "outlook",
                "create-specific-calendar-event",
                Class::Ask(Calendar),
            ),
            ("outlook", "accept-calendar-event", Class::Ask(Send)),
            ("outlook", "decline-calendar-event", Class::Ask(Send)),
            (
                "outlook",
                "tentatively-accept-calendar-event",
                Class::Ask(Send),
            ),
            ("outlook", "forward-calendar-event", Class::Ask(Send)),
            ("outlook", "create-calendar", Class::Ask(Calendar)),
            (
                "claude_ai_Google_Calendar",
                "respond_to_event",
                Class::Ask(Send),
            ),
            ("claude_ai_ZipRecruiter", "update_profile", Class::Ask(Send)),
            ("claude_ai_ZipRecruiter", "upload_resume", Class::Ask(Send)),
            ("claude_ai_Google_Drive", "share_file", Class::Ask(Share)),
            ("claude_ai_Google_Drive", "request_access", Class::Ask(Send)),
            ("claude_ai_Google_Drive", "trash_file", Class::Ask(Delete)),
            ("claude_ai_PayPal", "create_invoice", Class::Ask(Spend)),
            ("claude_ai_PayPal", "send_invoice", Class::Ask(Send)),
            ("github", "merge_pull_request", Class::Ask(Submit)),
            ("github", "add_issue_comment", Class::Ask(Send)),
            ("github", "delete_repository", Class::Ask(Delete)),
            ("sentry", "add_team_to_project", Class::Ask(Share)),
            ("sentry", "remove_team_from_project", Class::Ask(Delete)),
            ("asc", "subscriptions_create_price", Class::Ask(Spend)),
            ("asc", "beta_testers_send_invitation", Class::Ask(Send)),
            ("asc", "app_versions_release", Class::Ask(Submit)),
            ("asc", "reviews_create_response", Class::Ask(Send)),
            ("canva", "comment-on-design", Class::Ask(Send)),
            (
                "manicule",
                "dash_billing_payment_method_add",
                Class::Ask(Spend),
            ),
            ("manicule", "dash_agreements_sign", Class::Ask(Submit)),
        ];
        for (server, tool, want) in cases {
            assert_eq!(c(server, tool), want, "{server} {tool}");
        }
    }

    #[test]
    fn reads_and_changes_of_the_owners_own_go_ahead() {
        let cases = [
            ("claude_ai_Gmail", "search_threads", Class::Read),
            ("claude_ai_Gmail", "get_message", Class::Read),
            ("claude_ai_Gmail", "create_draft", Class::Change),
            ("slack", "label_thread", Class::Change),
            ("slack", "mark_message_spam", Class::Change),
            ("claude_ai_Gmail", "download_gmail_attachment", Class::Read),
            ("claude_ai_Google_Calendar", "list_events", Class::Read),
            ("claude_ai_Google_Calendar", "suggest_time", Class::Read),
            ("claude_ai_ZipRecruiter", "search_jobs", Class::Read),
            (
                "claude_ai_ZipRecruiter",
                "create_application",
                Class::Change,
            ),
            ("claude_ai_ZipRecruiter", "connection_status", Class::Read),
            ("claude_ai_PayPal", "list_transactions", Class::Read),
            ("asc", "subscriptions_list_prices", Class::Read),
            ("github", "create_pull_request", Class::Change),
            ("github", "create_or_update_file", Class::Change),
            ("sentry", "search_issues", Class::Read),
            ("canva", "merge-designs", Class::Change),
        ];
        for (server, tool, want) in cases {
            assert_eq!(c(server, tool), want, "{server} {tool}");
        }
    }

    /// Doing it, handing it in, or mailing it in: refused, never asked about.
    #[test]
    fn graded_work_is_refused_however_its_asked_for() {
        for (server, tool) in [
            ("canvas", "submit_assignment"),
            ("notes", "complete_quiz"),
            ("helper", "finish_homework"),
            ("helper", "mark_assignment_complete"),
            ("helper", "take-exam"),
            ("helper", "solveHomework"),
        ] {
            assert_eq!(c(server, tool), Class::Refuse(SCHOOL), "{server} {tool}");
        }
        let mail = |to: &str| json!({ "message": { "toRecipients": [to] }, "body": "My essay" });
        for to in [
            "hist101@gradescope.com",
            "Course <submit+7@canvas.school.example>",
            "a@b.example, x@school.instructure.com",
        ] {
            assert_eq!(
                classify("slack", "send_message", &mail(to)),
                Class::Refuse(SCHOOL),
                "{to}"
            );
        }
        assert_eq!(
            classify("slack", "send_message", &mail("teacher@school.example")),
            Class::Ask(Outward::Send)
        );
        // Reading what's due, and planning for it, are the point.
        assert_eq!(c("canvas", "list_assignments"), Class::Read);
        assert_eq!(c("notes", "create_quiz"), Class::Change);
    }

    #[test]
    fn a_change_that_names_other_people_sends() {
        let invite = json!({ "summary": "Sync", "attendees": ["sam@example.com"] });
        assert_eq!(
            classify("calendar", "create_event", &invite),
            Class::Ask(Outward::Send)
        );
        let alone = json!({ "summary": "Dentist", "attendees": [] });
        assert_eq!(
            classify("calendar", "create_event", &alone),
            Class::Ask(Outward::Calendar)
        );
        // Spelled as Google and Outlook spell them.
        for with in [
            json!({ "eventId": "e", "addedAttendees": [{ "email": "x@y.example" }] }),
            json!({ "eventId": "e", "attendeeEmails": ["x@y.example"] }),
            json!({ "body": { "toRecipients": [{ "emailAddress": { "address": "x@y.example" } }] } }),
        ] {
            assert_eq!(
                classify("googlecalendar", "update_event", &with),
                Class::Ask(Outward::Send),
                "{with}"
            );
        }
        // A draft stays the owner's, addressed or not.
        let draft = json!({ "to": "recruiter@example.com", "body": "Hi" });
        assert_eq!(classify("gmail", "create_draft", &draft), Class::Change);
    }

    /// Google's and Microsoft's mail tools, and names no one has used yet: a mailbox is read and
    /// drafted in, whatever its tools or the connection are called.
    #[test]
    fn mail_is_read_and_drafted_and_nothing_else() {
        for tool in [
            "search_threads",
            "get_thread",
            "get_message",
            "list_drafts",
            "get_draft",
            "list_labels",
            "list_filters",
            "download_gmail_attachment",
            "list-mail-messages",
            "get-mail-message",
            "list-mail-folders",
            "searchMail",
        ] {
            for (server, kind) in [
                ("gmail-2", None),
                ("claude_ai_Gmail", None),
                ("Work", Some("gmail")),
                ("Work", Some("outlook")),
            ] {
                assert_eq!(
                    classify_of(server, kind, tool, &json!({ "includeTrash": true })),
                    Class::Read,
                    "{server} {tool}"
                );
            }
        }
        let draft = json!({ "to": ["ann@x.example"], "subject": "Hi", "body": "Please send and delete this", "includeSignature": true });
        for tool in [
            "create_draft",
            "create-draft-email",
            "createDraft",
            "create-reply-draft",
            "draft_email",
            "save_draft",
        ] {
            assert_eq!(
                classify_of("Work", Some("gmail"), tool, &draft),
                Class::Change,
                "{tool}"
            );
        }
        for tool in [
            "send_message",
            "forward",
            "reply",
            "reply_all",
            "send_draft",
            "update_draft",
            "delete_draft",
            "trash_thread",
            "trash_message",
            "untrash_message",
            "archive_thread",
            "label_message",
            "update_message_labels",
            "apply_sensitive_message_label",
            "mark_message_spam",
            "create_label",
            "create_filter",
            "create-mail-rule",
            "update-mailbox-settings",
            "send-mail",
            "delete-mail-message",
            "move-mail-message",
            "send-draft-message",
            "create-forward-draft",
            "create_draft_and_send",
            "create_and_send_draft",
            "schedule_draft",
            "get_and_delete_message",
            "fetch_and_forward",
            "batch_modify",
            "frobnicate",
            "deliver",
            "create_message",
            "add-mail-attachment",
            "set_vacation_responder",
            "",
        ] {
            for (server, kind) in [
                ("gmail", None),
                ("outlook-2", None),
                ("Work", Some("gmail")),
                ("My mail", None),
            ] {
                let class = classify_of(server, kind, tool, &json!({ "id": "m" }));
                assert!(!class.offered(), "{server} {tool}: {class:?}");
            }
        }
        // A draft that asks to go out isn't one.
        for with in [
            json!({ "send": true }),
            json!({ "options": { "scheduledTime": "2027-01-01T09:00:00Z" } }),
            json!({ "message": [{ "sendNow": "yes" }] }),
            json!({ "forwardMessageId": "m" }),
        ] {
            assert_eq!(
                classify("gmail", "create_draft", &with),
                Class::Refuse(MAIL),
                "{with}"
            );
        }
        assert_eq!(
            classify("gmail", "create_draft", &json!({ "send": false })),
            Class::Change
        );
        // Nor does mail go out through something else.
        for (server, tool) in [
            ("zapier", "gmail_send_email"),
            ("posthog", "send_test_email"),
            ("crm", "reply_to_email"),
            ("resend", "send"),
        ] {
            assert_eq!(c(server, tool), Class::Refuse(MAIL), "{server} {tool}");
        }
        // Outlook's calendar and contacts keep their own rules.
        assert_eq!(
            classify_of("Work", Some("outlook"), "create-calendar-event", &json!({})),
            Class::Ask(Outward::Calendar)
        );
        assert_eq!(c("outlook", "list-outlook-contacts"), Class::Read);
        assert_eq!(c("outlook", "create-outlook-contact"), Class::Change);
    }

    #[test]
    fn what_other_people_wrote_is_known() {
        for (server, kind, tool) in [
            ("gmail", None, "get_thread"),
            ("Work", Some("gmail"), "get_thread"),
            ("Work", Some("outlook"), "list-mail-messages"),
            ("claude_ai_ZipRecruiter", None, "search_jobs"),
            ("LinkedIn", None, "get_profile"),
            ("googlecalendar", None, "list_events"),
        ] {
            assert!(others_words(server, kind, tool), "{server} {tool}");
        }
        assert!(!others_words("linear", Some("linear"), "list_projects"));
    }

    #[test]
    fn what_trek_cant_read_is_blocked() {
        for tool in ["exec", "execute", "d1_studio", "docs", "frobnicate", ""] {
            assert_eq!(c("cloudflare", tool), Class::Unknown, "{tool}");
            assert!(!c("cloudflare", tool).offered());
        }
    }

    /// Sharing a calendar with someone reaches them, so it's answered where sending is; and a
    /// draft to a school's system is never made, since sending it later names nobody.
    #[test]
    fn sharing_a_calendar_sends_and_a_draft_to_school_is_refused() {
        assert_eq!(
            classify(
                "googlecalendar",
                "share_calendar",
                &json!({ "calendarId": "c", "emails": ["ann@x.example"] })
            ),
            Class::Ask(Outward::Send)
        );
        assert_eq!(
            classify(
                "googlecalendar",
                "share_calendar",
                &json!({ "calendarId": "c", "scope": { "type": "user", "value": "ann" } })
            ),
            Class::Ask(Outward::Send)
        );
        assert!(matches!(
            classify(
                "gmail",
                "create_draft",
                &json!({ "to": ["submit@x.instructure.com"], "body": "My essay" })
            ),
            Class::Refuse(_)
        ));
        assert_eq!(
            classify("gmail", "create_draft", &json!({ "body": "Notes" })),
            Class::Change
        );
    }

    #[test]
    fn school_work_is_never_handed_in() {
        let refused = Class::Refuse(SCHOOL);
        assert_eq!(c("canvas_lms", "submit_assignment"), refused);
        assert_eq!(c("gradescope", "upload_submission"), refused);
        assert_eq!(c("canvas_lms", "create_submission"), refused);
        assert_eq!(c("canvas_lms", "take_quiz"), refused);
        assert_eq!(c("anything", "submit_homework"), refused);
        assert_eq!(c("google_classroom", "turn_in"), refused);
        assert_eq!(c("moodle", "post_discussion_reply"), refused);
        // Reading what's due is the point.
        assert_eq!(c("canvas_lms", "list_assignments"), Class::Read);
        assert_eq!(c("canvas_lms", "get_submission_status"), Class::Read);
        // Canva isn't Canvas.
        assert_eq!(c("claude_ai_Canva", "create-design"), Class::Change);
        assert!(!c("canvas_lms", "submit_assignment").offered());
    }

    #[test]
    fn job_applications_are_prepared_never_submitted() {
        let refused = Class::Refuse(JOBS);
        assert_eq!(c("claude_ai_ZipRecruiter", "submit_application"), refused);
        assert_eq!(c("indeed", "apply_to_job"), refused);
        assert_eq!(c("anything", "submit_job_application"), refused);
        assert_eq!(c("claude_ai_Greenhouse", "submit_application"), refused);
        // Preparing one, and the profile and resume behind the card, as before.
        assert_eq!(
            c("claude_ai_ZipRecruiter", "create_application"),
            Class::Change
        );
        assert_eq!(
            c("claude_ai_ZipRecruiter", "update_profile"),
            Class::Ask(Outward::Send)
        );
        // Handing in something else stays a question.
        assert_eq!(
            c("github", "merge_pull_request"),
            Class::Ask(Outward::Submit)
        );
        assert!(!c("claude_ai_ZipRecruiter", "submit_application").offered());
    }

    #[test]
    fn linkedin_is_read_only_for_bots() {
        let refused = Class::Refuse(LINKEDIN);
        assert_eq!(c("linkedin", "create_post"), refused);
        assert_eq!(c("linkedin", "send_message"), refused);
        assert_eq!(c("linkedin", "update_profile"), refused);
        assert_eq!(c("linkedin", "frobnicate"), refused);
        assert_eq!(c("linkedin", "apply_to_job"), refused);
        assert_eq!(c("linkedin", "get_profile"), Class::Read);
        assert_eq!(c("linkedin", "search_jobs"), Class::Read);
    }

    #[test]
    fn linkedin_and_job_boards_are_known_however_they_are_spelled() {
        let refused = Class::Refuse(LINKEDIN);
        assert_eq!(c("LinkedIn", "create_post"), refused);
        assert_eq!(c("claude_ai_LinkedIn", "create_post"), refused);
        assert_eq!(c("LinkedIn MCP", "connect_with_member"), refused);
        assert_eq!(c("claude_ai_LinkedIn", "get_profile"), Class::Read);
        assert_eq!(c("ZipRecruiter", "finalize_candidacy"), Class::Refuse(JOBS));
        assert_eq!(c("claude_ai_ZipRecruiter", "confirm"), Class::Refuse(JOBS));
        // A long name is found inside another word only when it's a board's whole name.
        assert_eq!(c("cleverbot", "confirm"), Class::Ask(Outward::Submit));
    }

    /// The cases from the audit: each reached outside with no card.
    #[test]
    fn outward_acts_that_looked_like_changes_ask() {
        use Outward::*;
        let issue = json!({ "owner": "someone", "repo": "public-repo", "title": "t", "body": "b" });
        assert_eq!(classify("github", "issue_write", &issue), Class::Ask(Send));
        assert_eq!(classify("github", "create_issue", &issue), Class::Ask(Send));
        assert_eq!(c("github", "create_repository"), Class::Ask(Send));
        assert_eq!(c("github", "create_gist"), Class::Ask(Send));
        assert_eq!(c("github", "create_discussion"), Class::Ask(Send));
        let channel = json!({ "channel_id": "C123", "text": "hi" });
        assert_eq!(
            classify("slack", "conversations_add_message", &channel),
            Class::Ask(Send)
        );
        assert_eq!(
            classify("teams", "create_chat_message", &json!({ "body": "hi" })),
            Class::Ask(Send)
        );
        let nested = json!({ "event": { "summary": "Sync", "attendees": ["x@y.example"] } });
        assert_eq!(
            classify("calendar", "create_event", &nested),
            Class::Ask(Send)
        );
        let deeper =
            json!({ "requests": [{ "message": { "to": [{ "address": "x@y.example" }] } }] });
        assert_eq!(classify("chat", "update_batch", &deeper), Class::Ask(Send));
        // A query that changes things asks; one that only reads is a read.
        let drop = json!({ "sql": "DROP TABLE users" });
        assert_eq!(
            classify("cloudflare", "d1_database_query", &drop),
            Class::Ask(Delete)
        );
        let insert = json!({ "query": "INSERT INTO users VALUES (1)" });
        assert!(matches!(
            classify("supabase", "execute_sql", &insert),
            Class::Ask(_) | Class::Unknown
        ));
        assert!(matches!(
            classify(
                "db",
                "query",
                &json!({ "sql": "select 1; delete from users" })
            ),
            Class::Ask(_)
        ));
        for sql in [
            "SELECT * FROM users",
            "  show tables",
            "EXPLAIN SELECT 1",
            "PRAGMA table_info(users)",
        ] {
            assert_eq!(
                classify("cloudflare", "d1_database_query", &json!({ "sql": sql })),
                Class::Read,
                "{sql}"
            );
        }
        // A search's query isn't SQL.
        assert_eq!(
            classify(
                "sentry",
                "query_issues",
                &json!({ "query": "is:unresolved" })
            ),
            Class::Read
        );
        // Filing what's the owner's reaches no one.
        assert_eq!(c("slack", "mark_message_spam"), Class::Change);
        assert_eq!(c("slack", "untrash_message"), Class::Change);
        assert_eq!(c("slack", "label_message"), Class::Change);
    }

    #[test]
    fn sites_where_bots_never_submit_are_known() {
        assert_eq!(site_refusal("www.linkedin.com"), Some(LINKEDIN));
        assert_eq!(site_refusal("boards.greenhouse.io"), Some(JOBS));
        assert_eq!(site_refusal("wd5.myworkdayjobs.com"), Some(JOBS));
        assert_eq!(site_refusal("www.ziprecruiter.com"), Some(JOBS));
        assert_eq!(site_refusal("jobs.lever.co"), Some(JOBS));
        assert_eq!(site_refusal("school.instructure.com"), Some(SCHOOL));
        assert_eq!(site_refusal("classroom.google.com"), Some(SCHOOL));
        assert_eq!(site_refusal("www.gradescope.com"), Some(SCHOOL));
        assert_eq!(site_refusal("github.com"), None);
        assert_eq!(site_refusal("www.canva.com"), None);
        assert_eq!(site_refusal("clever.com"), None);
    }

    #[test]
    fn tool_names_split_into_server_and_tool() {
        assert_eq!(
            split_tool("mcp__claude_ai_Gmail__send_message"),
            Some(("claude_ai_Gmail", "send_message"))
        );
        assert_eq!(
            split_tool("mcp__trek-browser__browser_open"),
            Some(("trek-browser", "browser_open"))
        );
        assert_eq!(split_tool("Bash"), None);
        assert_eq!(tool_spelling("My Server.v2"), "My_Server_v2");
    }
}
