//! The audit log: `<data>/audit/connections.jsonl`, one JSON line for each request for a secret,
//! each answer and each outcome. It's private (0600 in a 0700 folder, `trek_private`), never sent
//! anywhere, and holds references, never values.
//!
//! Each line carries the SHA-256 of the line before it, and the newest line's hash is kept in the
//! Keychain (`audit:connections`, build-tied). An edit breaks the chain; cutting lines off the end
//! no longer matches the kept hash, and nor does a change to the newest line. Going on from such a
//! log would make it whole again, so Trek first writes a line saying it was changed
//! ([`Kind::Altered`]), and the log reads as changed from then on. None of this stops a program
//! running as the user from deleting the file, but Trek then says the log was tampered with instead
//! of showing a clean slate.
//!
//! Lines older than a year go, from the front (`RETENTION_DAYS`): the chain still holds from the
//! first line kept.

use crate::keychain::{Lookup, later};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

/// The Keychain's name for the newest line's hash, in the user's own data folder.
pub const HEAD_ACCOUNT: &str = "audit:connections";

/// The Keychain's name for it in this data folder: another one (`TREK_DATA_DIR`, a test) shares the
/// Keychain with the user's own Trek, and neither log is to look changed for the other's lines.
pub fn head_account() -> String {
    if !crate::paths::moved() {
        return HEAD_ACCOUNT.into();
    }
    let folder = hash(&crate::paths::data_dir().to_string_lossy());
    format!("{HEAD_ACCOUNT}:{}", &folder[..12])
}

/// How long lines are kept.
pub const RETENTION_DAYS: i64 = 365;

/// The most lines `read` hands back.
pub const MAX_READ: usize = 2000;

/// What happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// An agent asked to use a secret.
    Requested,
    /// The user allowed it (once, or with a grant), or a grant did.
    Allowed,
    Denied,
    /// Nobody answered in time, or the turn ended first.
    Unanswered,
    /// Trek fetched the value and used it.
    Used,
    /// The provider refused, or the command couldn't run.
    Failed,
    /// Trek refused before asking (a deny rule, a provider switched off).
    Refused,
    /// The user made or revoked a grant.
    Granted,
    Revoked,
    /// A payment (`crate::payments`): an agent asked to buy something.
    PurchaseRequested,
    /// The user approved it on Trek's card, with their presence (Touch ID).
    PurchaseApproved,
    /// The provider's own approval came (Link's app).
    ProviderApproved,
    /// The provider issued the credential (brand and last four only are kept).
    CredentialIssued,
    /// Trek filled it into the checkout.
    Filled,
    /// The user opened a checkout an agent put together (Shop): they pay on the shop's page, so
    /// Trek doesn't know whether they did.
    CheckoutOpened,
    /// How the purchase ended: denied, expired, failed, canceled, or done.
    PurchaseOutcome,
    /// Trek found that the log's newest line wasn't the one it wrote: what stands before this may
    /// not be all that happened.
    Altered,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Requested => "Asked",
            Kind::Allowed => "Allowed",
            Kind::Denied => "Denied",
            Kind::Unanswered => "Not answered",
            Kind::Used => "Used",
            Kind::Failed => "Failed",
            Kind::Refused => "Refused",
            Kind::Granted => "Granted",
            Kind::Revoked => "Revoked",
            Kind::PurchaseRequested => "Purchase asked",
            Kind::PurchaseApproved => "Purchase approved",
            Kind::ProviderApproved => "Approved in Link",
            Kind::CheckoutOpened => "Checkout opened",
            Kind::CredentialIssued => "Card issued",
            Kind::Filled => "Filled",
            Kind::PurchaseOutcome => "Purchase ended",
            Kind::Altered => "Log changed",
        }
    }
}

/// One line.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    /// Unix milliseconds.
    pub at: i64,
    pub kind: Option<Kind>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub thread: String,
    /// The thread's title, as it was.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub thread_title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub project: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub agent: String,
    /// The computer the thread runs on.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub machine: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub references: Vec<String>,
    /// `run` or `file`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub mode: String,
    /// The command as the card showed it, values taken out.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub command: String,
    /// Who decided: this computer, a paired device by name, or a grant.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub by: String,
    /// Anything else worth keeping (an exit code, a provider's error, a grant's length).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub detail: String,
    /// A purchase's merchant, amount and provider ids (`crate::payments`); never card details.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub purchase: Option<crate::payments::AuditPurchase>,
    /// The SHA-256 of the line before (hex), empty for the first.
    #[serde(default)]
    pub prev: String,
}

pub fn dir() -> PathBuf {
    crate::paths::data_dir().join("audit")
}

pub fn file() -> PathBuf {
    dir().join("connections.jsonl")
}

/// One writer at a time, in this process, and the hash of the last line it wrote, by file.
static WRITING: Mutex<BTreeMap<PathBuf, String>> = Mutex::new(BTreeMap::new());

pub(crate) fn hash(line: &str) -> String {
    hex::encode(Sha256::digest(line.as_bytes()))
}

/// Whether a log's newest line (`newest`, its hash) isn't the one Trek wrote last, which is what this
/// process wrote (`ours`) or what the Keychain has (`head`: another Trek may have gone on since, and
/// a write there may have failed). Without either Trek can't tell, and goes on.
pub(crate) fn changed(newest: Option<&str>, ours: Option<&str>, head: &Lookup) -> bool {
    match (ours, head) {
        (ours, Lookup::Found(head)) => !ends_at(newest, head) && (ours.is_none() || newest != ours),
        (Some(ours), _) => newest != Some(ours),
        (None, _) => false,
    }
}

/// Whether `head` says a log ends at `newest`: it has two hashes while a line is being written, and
/// after a write that was cut short.
fn ends_at(newest: Option<&str>, head: &str) -> bool {
    newest.is_some_and(|n| head.split(' ').any(|h| h == n))
}

/// What the Keychain has for a log that ends at `newest`. Before each data folder had a name of its
/// own there, they all had one.
fn head(newest: Option<&str>) -> Lookup {
    let account = head_account();
    let here = crate::keychain::read(&account);
    if here == Lookup::Missing
        && account != HEAD_ACCOUNT
        && let Lookup::Found(h) = crate::keychain::read(HEAD_ACCOUNT)
        && ends_at(newest, &h)
    {
        return Lookup::Found(h);
    }
    here
}

/// How many lines were added since Trek started.
static ADDED: AtomicU64 = AtomicU64::new(0);

/// Goes up with every line added, at once: what was read of the log before is old then.
pub fn revision() -> u64 {
    ADDED.load(Ordering::SeqCst)
}

/// Add `event` without waiting for it: it's written after the ones before it, off this thread
/// (`keychain::later`), and whoever reads the log reads it too.
pub fn note(mut event: Event) {
    if event.at == 0 {
        event.at = chrono::Utc::now().timestamp_millis();
    }
    // With what's secret now: by the time it's written, a quit may have let go of it.
    scrub(&mut event);
    later::push(move || {
        if let Err(e) = append(event) {
            tracing::warn!("couldn't write the connections audit log: {e}");
        }
    });
    // After it's queued: a read that begins at this count waits for the line.
    ADDED.fetch_add(1, Ordering::SeqCst);
}

/// Add `event` (its `at`, when unset, and `prev` are filled in). Values in its text are taken out
/// first. When the last line isn't the one Trek wrote, a line saying so goes before it. It asks the
/// Keychain: off the window's thread, where [`note`] is for.
pub fn append(event: Event) -> std::io::Result<()> {
    let mut last = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    trek_private::create_dir(&dir())?;
    let path = file();
    let existing = std::fs::read_to_string(&path).unwrap_or_default();
    let newest = newest(&existing);
    let (ours, head) = (last.get(&path).cloned(), head(newest.as_deref()));
    if changed(newest.as_deref(), ours.as_deref(), &head) {
        // What the log ended at before that: until the line is in the file, the Keychain goes on
        // saying so, and a write that fails leaves the log as changed as it was.
        let trusted = match &head {
            Lookup::Found(h) => h.split(' ').next().map(str::to_string),
            _ => ours,
        };
        let altered = Event {
            kind: Some(Kind::Altered),
            by: "Trek".into(),
            detail: "The log was changed outside Trek. What stands before this line may not be all that happened.".into(),
            ..Default::default()
        };
        let hash = write(altered, Some(trusted.unwrap_or_default()))?;
        last.insert(path.clone(), hash);
    }
    let hash = write(event, None)?;
    last.insert(path, hash);
    Ok(())
}

/// The hash of the last line in `text`.
fn newest(text: &str) -> Option<String> {
    text.lines().rfind(|l| !l.trim().is_empty()).map(hash)
}

/// Take what's secret out of `event`'s words.
fn scrub(event: &mut Event) {
    let known = crate::session_secrets::known();
    for text in [&mut event.command, &mut event.detail] {
        crate::session_secrets::scrub_string(text, &known);
    }
}

/// Write one line, after whatever is there: its hash. `trusted`: the end the Keychain vouches for
/// while it's written, where that isn't the line before it.
fn write(mut event: Event, trusted: Option<String>) -> std::io::Result<String> {
    let path = file();
    let existing = std::fs::read_to_string(&path).unwrap_or_default();
    event.prev = newest(&existing).unwrap_or_default();
    if event.at == 0 {
        event.at = chrono::Utc::now().timestamp_millis();
    }
    scrub(&mut event);
    let line = serde_json::to_string(&event).map_err(std::io::Error::other)?;
    let cutoff = event.at - RETENTION_DAYS * 86_400_000;
    let stale = existing
        .lines()
        .take_while(|l| serde_json::from_str::<Event>(l).is_ok_and(|e| e.at < cutoff))
        .count();
    let hash = hash(&line);
    // Both ends while it's written, so a crash in between doesn't read as someone's change.
    let account = head_account();
    let before = trusted.as_ref().unwrap_or(&event.prev);
    let _ = crate::keychain::write(&account, format!("{before} {hash}").trim());
    if existing.is_empty() || stale > 0 {
        // A new file, or the oldest lines go: written whole, privately.
        let mut kept: Vec<&str> = existing
            .lines()
            .skip(stale)
            .filter(|l| !l.trim().is_empty())
            .collect();
        kept.push(&line);
        let mut all = kept.join("\n");
        all.push('\n');
        trek_private::write(&path, all.as_bytes())?;
    } else {
        let mut f = std::fs::OpenOptions::new().append(true).open(&path)?;
        // A line whose end was taken off doesn't swallow this one.
        let start = if existing.ends_with('\n') { "" } else { "\n" };
        f.write_all(format!("{start}{line}\n").as_bytes())?;
    }
    let _ = crate::keychain::write(&account, &hash);
    Ok(hash)
}

/// Whether the log is as Trek left it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Integrity {
    /// Every line follows from the one before, and the last is the one Trek wrote.
    Intact,
    /// Nothing has been written.
    Empty,
    /// Line `n` (from 1) doesn't follow from the one before: something was changed or taken out.
    Broken(usize),
    /// The last line isn't the one Trek wrote last: lines were cut off the end, or the file was
    /// replaced or deleted.
    Truncated,
    /// The Keychain's hash couldn't be read (another build wrote it): the chain was checked, the
    /// end couldn't be.
    Unchecked,
}

/// The newest `limit` events, newest first, and whether the log holds together.
pub fn read(limit: usize) -> (Vec<Event>, Integrity) {
    later::settle();
    let text = std::fs::read_to_string(file()).unwrap_or_default();
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let integrity = whole(&lines, 0);
    let events = lines
        .iter()
        .rev()
        .take(limit.min(MAX_READ))
        .filter_map(|l| serde_json::from_str::<Event>(l).ok())
        .collect();
    (events, integrity)
}

/// Every event from `at` (Unix ms) on, oldest first, however many lines that is, and whether the
/// log holds together: what Trek's record of spending starts from (`payments::limits`), which
/// mustn't stop at [`MAX_READ`] lines.
pub fn since(at: i64) -> (Vec<Event>, Integrity) {
    later::settle();
    let text = std::fs::read_to_string(file()).unwrap_or_default();
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let integrity = whole(&lines, at);
    let events = lines
        .iter()
        .filter_map(|l| serde_json::from_str::<Event>(l).ok())
        .filter(|e| e.at >= at)
        .collect();
    (events, integrity)
}

/// Whether `lines` follow from one another and end where `head` says: any log kept this way
/// (the staff's trail too, `crate::staff::trail`), since only each line's `prev` is read.
pub(crate) fn check(lines: &[&str], head: &crate::keychain::Lookup) -> Integrity {
    #[derive(Deserialize)]
    struct Link {
        #[serde(default)]
        prev: String,
    }
    for (i, pair) in lines.windows(2).enumerate() {
        let prev = serde_json::from_str::<Link>(pair[1]).ok().map(|e| e.prev);
        if prev.as_deref() != Some(hash(pair[0]).as_str()) {
            return Integrity::Broken(i + 2);
        }
    }
    match (lines.last(), head) {
        (None, crate::keychain::Lookup::Missing) => Integrity::Empty,
        (None, _) => Integrity::Truncated,
        (Some(_), crate::keychain::Lookup::Locked) => Integrity::Unchecked,
        (Some(last), crate::keychain::Lookup::Found(h)) if ends_at(Some(&hash(last)), h) => {
            Integrity::Intact
        }
        (Some(_), _) => Integrity::Truncated,
    }
}

/// Whether `lines` are as Trek left them, as far as what happened since `at` goes: found changed
/// once, the log stays so (what went is gone), but a change before then took nothing from since.
fn whole(lines: &[&str], at: i64) -> Integrity {
    let newest = lines.last().map(|l| hash(l));
    let integrity = check(lines, &head(newest.as_deref()));
    if !matches!(integrity, Integrity::Intact | Integrity::Unchecked) {
        return integrity;
    }
    lines
        .iter()
        .position(|l| {
            serde_json::from_str::<Event>(l)
                .is_ok_and(|e| e.kind == Some(Kind::Altered) && e.at >= at)
        })
        .map_or(integrity, |i| Integrity::Broken(i + 1))
}

/// Every event as CSV, oldest first, for the user to keep.
pub fn csv() -> String {
    later::settle();
    let text = std::fs::read_to_string(file()).unwrap_or_default();
    let mut out = String::from(
        "time,event,project,thread,agent,machine,references,mode,command,by,detail,merchant,merchant_url,amount,currency,provider_request_id,card\n",
    );
    let cell = |s: &str| csv_cell(s);
    for e in text
        .lines()
        .filter_map(|l| serde_json::from_str::<Event>(l).ok())
    {
        let time = chrono::DateTime::from_timestamp_millis(e.at)
            .map(|t| t.to_rfc3339())
            .unwrap_or_default();
        let p = e.purchase.clone().unwrap_or_default();
        let amount = if p.currency.is_empty() {
            String::new()
        } else {
            crate::payments::money(p.amount, &p.currency)
        };
        let card = match (p.card_brand.as_str(), p.card_last4.as_str()) {
            ("", "") => String::new(),
            (b, l) => format!("{b} {l}").trim().to_string(),
        };
        let row = [
            time.as_str(),
            e.kind.map(Kind::label).unwrap_or_default(),
            &e.project,
            &e.thread_title,
            &e.agent,
            &e.machine,
            &e.references.join(" "),
            &e.mode,
            &e.command,
            &e.by,
            &e.detail,
            &p.merchant,
            &p.merchant_url,
            &amount,
            &p.currency,
            &p.provider_request_id,
            &card,
        ]
        .map(cell)
        .join(",");
        out.push_str(&row);
        out.push('\n');
    }
    out
}

/// One CSV cell, quoted. A cell a spreadsheet would run as a formula starts with a quote.
pub(crate) fn csv_cell(s: &str) -> String {
    let s = if s.starts_with(['=', '+', '-', '@']) {
        format!("'{s}")
    } else {
        s.to_string()
    };
    format!("\"{}\"", s.replace('"', "\"\""))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A data folder of this test's own, empty.
    fn own_folder(name: &str) {
        let dir = std::env::temp_dir().join(format!("trek-audit-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        crate::paths::isolate_thread(dir);
    }

    fn line(at: i64, prev: &str) -> String {
        serde_json::to_string(&Event {
            at,
            kind: Some(Kind::Used),
            references: vec!["keychain://T".into()],
            prev: prev.into(),
            ..Default::default()
        })
        .unwrap()
    }

    #[test]
    fn the_chain_shows_an_edit_and_a_cut() {
        let a = line(1, "");
        let b = line(2, &hash(&a));
        let c = line(3, &hash(&b));
        let lines = [a.as_str(), b.as_str(), c.as_str()];
        assert_eq!(check(&lines, &Lookup::Found(hash(&c))), Integrity::Intact);
        assert_eq!(check(&lines, &Lookup::Locked), Integrity::Unchecked);
        // Cut off the end.
        assert_eq!(
            check(&lines[..2], &Lookup::Found(hash(&c))),
            Integrity::Truncated
        );
        // An edit in the middle.
        let edited = b.replace("keychain://T", "keychain://X");
        assert_eq!(
            check(
                &[a.as_str(), edited.as_str(), c.as_str()],
                &Lookup::Found(hash(&c))
            ),
            Integrity::Broken(3)
        );
        // Deleted, though Trek wrote some.
        assert_eq!(check(&[], &Lookup::Found(hash(&c))), Integrity::Truncated);
        assert_eq!(check(&[], &Lookup::Missing), Integrity::Empty);
    }

    /// An edit to the newest line, or lines cut off the end, showed until Trek wrote the next line
    /// after it, which made the log whole again.
    #[test]
    fn a_log_changed_at_its_end_stays_changed_once_trek_writes_on() {
        own_folder("changed");
        let say = |detail: &str| {
            append(Event {
                kind: Some(Kind::Denied),
                detail: detail.into(),
                ..Default::default()
            })
            .unwrap()
        };
        say("first");
        say("the last one");
        assert_eq!(read(10).1, Integrity::Intact);
        let text = std::fs::read_to_string(file()).unwrap();
        std::fs::write(file(), text.replace("the last one", "someone else's")).unwrap();
        assert_eq!(read(10).1, Integrity::Truncated);
        say("after it");
        assert!(matches!(read(10).1, Integrity::Broken(_)), "{:?}", read(10));
        say("and on");
        assert!(matches!(read(10).1, Integrity::Broken(_)));
        // The line that says so is there for the user, and what came after it holds together.
        let (events, _) = read(10);
        let altered = events
            .iter()
            .find(|e| e.kind == Some(Kind::Altered))
            .unwrap();
        assert_eq!(since(altered.at + 1).1, Integrity::Intact);
        assert_eq!(events.len(), 5);
    }

    /// The line saying so couldn't be written (a full disk, a file made read only): the log that was
    /// changed doesn't come to read as whole for having been tried.
    #[test]
    fn a_changed_log_stays_changed_when_trek_cannot_write_to_it() {
        own_folder("unwritable");
        let say = |detail: &str| {
            append(Event {
                kind: Some(Kind::Denied),
                detail: detail.into(),
                ..Default::default()
            })
        };
        say("first").unwrap();
        say("the last one").unwrap();
        let text = std::fs::read_to_string(file()).unwrap();
        std::fs::write(file(), text.replace("the last one", "someone else's")).unwrap();
        let locked = |on: bool| {
            let mut p = std::fs::metadata(file()).unwrap().permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            p.set_readonly(on);
            std::fs::set_permissions(file(), p).unwrap();
        };
        locked(true);
        // Someone who may write to any file (root) can't show this.
        if std::fs::OpenOptions::new()
            .append(true)
            .open(file())
            .is_ok()
        {
            locked(false);
            return;
        }
        for _ in 0..2 {
            assert!(say("after it").is_err());
            assert_eq!(read(10).1, Integrity::Truncated);
        }
        locked(false);
        say("after it").unwrap();
        assert!(matches!(read(10).1, Integrity::Broken(_)), "{:?}", read(10));
    }

    /// Logs from before any of this: one hash in the Keychain, under the one name there was.
    #[test]
    fn a_log_an_earlier_trek_wrote_is_whole_and_goes_on() {
        let a = line(1_900_000_000_000, "");
        let b = line(1_900_000_000_001, &hash(&a));
        let end = hash(&b);
        // As `check` had it, and as an append has it.
        assert_eq!(
            check(&[&a, &b], &Lookup::Found(end.clone())),
            Integrity::Intact
        );
        assert!(!changed(Some(&end), None, &Lookup::Found(end.clone())));
        // A line cut short by a crash, either side of it; and nothing to go by at all.
        let next = hash("the next one");
        for newest in [&end, &next] {
            assert!(!changed(
                Some(newest),
                None,
                &Lookup::Found(format!("{end} {next}"))
            ));
        }
        assert!(!changed(Some(&end), None, &Lookup::Locked));
        assert!(!changed(None, None, &Lookup::Missing));
        // Another end than Trek's, or none.
        assert!(changed(Some(&next), None, &Lookup::Found(end.clone())));
        assert!(changed(None, None, &Lookup::Found(end.clone())));
        assert!(changed(Some(&next), Some(&end), &Lookup::Locked));
        // On disk, with the hash where that Trek kept it.
        own_folder("earlier");
        std::fs::create_dir_all(dir()).unwrap();
        std::fs::write(file(), format!("{a}\n{b}\n")).unwrap();
        crate::keychain::write(HEAD_ACCOUNT, &end).unwrap();
        assert_eq!(read(10).1, Integrity::Intact);
        append(Event {
            at: 1_900_000_000_002,
            kind: Some(Kind::Used),
            ..Default::default()
        })
        .unwrap();
        let (events, integrity) = read(10);
        assert_eq!((events.len(), integrity), (3, Integrity::Intact));
    }

    #[test]
    fn a_csv_cell_never_runs_as_a_formula() {
        assert_eq!(csv_cell("=HYPERLINK(\"x\")"), "\"'=HYPERLINK(\"\"x\"\")\"");
        assert_eq!(csv_cell("op://Dev/a"), "\"op://Dev/a\"");
    }
}
