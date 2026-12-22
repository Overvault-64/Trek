//! The staff's trail: `<data>/bots/staff/bus.jsonl`, one JSON line for everything that went
//! between staff bots, and everything that was refused, held or allowed on the way
//! (`super::bus`). Kept as the connections' log is (`crate::secrets::audit`): private, each line
//! carrying the hash of the one before, the newest line's hash in the Keychain, secrets taken
//! out, a year kept, never sent anywhere. Changed outside Trek, it says so from then on.

use crate::keychain::later;
use crate::secrets::audit::{self, Integrity};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use trek_i18n::{Said, said};

/// The Keychain's name for `what` the staff keeps there, in this data folder: the newest line's
/// hash ([`head_account`]), or the state's ([`super::bus::seal_account`]).
pub(super) fn account(what: &str) -> String {
    let folder = audit::hash(&dir().to_string_lossy());
    format!("audit:staff:{what}:{}", &folder[..12])
}

/// The Keychain's name for the newest line's hash.
pub fn head_account() -> String {
    account("trail")
}

/// How long lines are kept.
pub const RETENTION_DAYS: i64 = 365;

/// The most lines [`read`] hands back.
pub const MAX_READ: usize = 1000;

/// The most of a message's text one line keeps.
const TEXT_KEPT: usize = 8000;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// The owner asked the lead.
    #[default]
    Request,
    /// The lead handed a bot a task.
    Task,
    /// A bot answered.
    Answer,
    /// The lead reported to the owner: the request is over.
    Report,
    /// Trek didn't carry a message: a loop, a repeat, too many, another bot's words.
    Refused,
    /// The owner allowed, or declined, a task that leaves this Mac.
    Allowed,
    Declined,
    /// A task came to nothing: it failed, was stopped or ran out of time.
    Failed,
    /// A day's or an hour's limit was neared, reached or raised.
    Limit,
    Paused,
    Resumed,
    /// Who is on the staff changed.
    Changed,
    /// Trek found its own files changed by something else.
    Altered,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Request => "Asked",
            Kind::Task => "Task",
            Kind::Answer => "Answer",
            Kind::Report => "Report",
            Kind::Refused => "Refused",
            Kind::Allowed => "Allowed",
            Kind::Declined => "Declined",
            Kind::Failed => "No answer",
            Kind::Limit => "Limit",
            Kind::Paused => "Paused",
            Kind::Resumed => "Resumed",
            Kind::Changed => "Staff changed",
            Kind::Altered => "Changed outside Trek",
        }
    }
}

fn unsaid(text: &Said) -> bool {
    text.is_empty()
}

/// One line.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// Unix milliseconds.
    pub at: i64,
    pub kind: Kind,
    /// The owner's request it serves.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub request: String,
    /// The task it is, or answers.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub task: String,
    /// The bots' ids and their names as they were. The owner is "you", Trek "trek", and Muse
    /// (Meta's), where it did something the owner lets it do by itself, "muse".
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub from: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub from_name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub to: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub to_name: String,
    /// Where the words come from: `owner`, `staff` or `outside`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub trust: String,
    #[serde(default, skip_serializing_if = "unsaid")]
    pub text: Said,
    /// Why it was refused, held or failed.
    #[serde(default, skip_serializing_if = "unsaid")]
    pub why: Said,
    /// The SHA-256 of the line before (hex), empty for the first.
    #[serde(default)]
    pub prev: String,
}

pub fn dir() -> PathBuf {
    crate::paths::data_dir().join("bots").join("staff")
}

pub fn file() -> PathBuf {
    dir().join("bus.jsonl")
}

/// One writer at a time, in this process, and the hash of the last line it wrote, by file.
static WRITING: Mutex<BTreeMap<PathBuf, String>> = Mutex::new(BTreeMap::new());

/// How many lines were added since Trek started.
static ADDED: AtomicU64 = AtomicU64::new(0);

/// Goes up with every line added, at once: what was read of the trail before is old then.
pub fn revision() -> u64 {
    ADDED.load(Ordering::SeqCst)
}

/// Add `entry` without waiting for it: it's written after the ones before it, off this thread
/// (`keychain::later`), and whoever reads the trail reads it too.
pub fn note(mut entry: Entry) {
    if entry.at == 0 {
        entry.at = chrono::Utc::now().timestamp_millis();
    }
    // With what's secret now: by the time it's written, a quit may have let go of it.
    scrub(&mut entry);
    later::push(move || {
        if let Err(e) = append(entry) {
            tracing::warn!("couldn't write the staff's trail: {e}");
        }
    });
    // After it's queued: a read that begins at this count waits for the line.
    ADDED.fetch_add(1, Ordering::SeqCst);
}

/// Add `entry` (its `at`, when unset, and `prev` are filled in), secrets taken out. When the last
/// line isn't the one Trek wrote, a line saying so goes first: going on from a changed trail would
/// make it whole again. It asks the Keychain: off the window's thread, where [`note`] is for.
pub fn append(entry: Entry) -> std::io::Result<()> {
    let mut last = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    trek_private::create_dir(&dir())?;
    let path = file();
    let newest = std::fs::read_to_string(&path)
        .unwrap_or_default()
        .lines()
        .rfind(|l| !l.trim().is_empty())
        .map(audit::hash);
    let ours = last
        .get(&path)
        .cloned()
        .or_else(|| crate::keychain::read(&head_account()).found());
    if ours.is_some() && ours != newest {
        let hash = write(Entry {
            kind: Kind::Altered,
            from: "trek".into(),
            from_name: "Trek".into(),
            text: said!("bot-trail-altered"),
            ..Default::default()
        })?;
        last.insert(path.clone(), hash);
    }
    let hash = write(entry)?;
    last.insert(path, hash);
    Ok(())
}

/// Take what's secret out of `entry`'s words.
fn scrub(entry: &mut Entry) {
    let known = crate::session_secrets::known();
    for text in [&mut entry.text, &mut entry.why] {
        *text = std::mem::take(text)
            .rewritten(|t| crate::session_secrets::scrub(t, &known).into_owned());
    }
}

/// Write one line, after whatever is there: its hash.
fn write(mut entry: Entry) -> std::io::Result<String> {
    let path = file();
    let existing = std::fs::read_to_string(&path).unwrap_or_default();
    entry.prev = existing
        .lines()
        .rfind(|l| !l.trim().is_empty())
        .map(audit::hash)
        .unwrap_or_default();
    if entry.at == 0 {
        entry.at = chrono::Utc::now().timestamp_millis();
    }
    scrub(&mut entry);
    for text in [&mut entry.text, &mut entry.why] {
        if text.chars().count() > TEXT_KEPT {
            *text = (text.chars().take(TEXT_KEPT).collect::<String>() + "…").into();
        }
    }
    let line = serde_json::to_string(&entry).map_err(std::io::Error::other)?;
    let cutoff = entry.at - RETENTION_DAYS * 86_400_000;
    let stale = existing
        .lines()
        .take_while(|l| serde_json::from_str::<Entry>(l).is_ok_and(|e| e.at < cutoff))
        .count();
    if existing.is_empty() || stale > 0 {
        // A new file, or the oldest lines go: written whole, privately.
        let mut all: String = existing
            .lines()
            .skip(stale)
            .filter(|l| !l.trim().is_empty())
            .flat_map(|l| [l, "\n"])
            .collect();
        all.push_str(&line);
        all.push('\n');
        trek_private::write(&path, all.as_bytes())?;
    } else {
        let mut f = std::fs::OpenOptions::new().append(true).open(&path)?;
        f.write_all(format!("{line}\n").as_bytes())?;
    }
    let hash = audit::hash(&line);
    let _ = crate::keychain::write(&head_account(), &hash);
    Ok(hash)
}

/// The newest `limit` entries, newest first, and whether the trail holds together.
pub fn read(limit: usize) -> (Vec<Entry>, Integrity) {
    later::settle();
    // Never between a line and its hash.
    let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let text = std::fs::read_to_string(file()).unwrap_or_default();
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let mut integrity = audit::check(&lines, &crate::keychain::read(&head_account()));
    // Found changed once, it stays so: what went is gone.
    if matches!(integrity, Integrity::Intact | Integrity::Unchecked)
        && let Some(at) = lines
            .iter()
            .position(|l| serde_json::from_str::<Entry>(l).is_ok_and(|e| e.kind == Kind::Altered))
    {
        integrity = Integrity::Broken(at + 1);
    }
    let entries = lines
        .iter()
        .rev()
        .take(limit.min(MAX_READ))
        .filter_map(|l| serde_json::from_str::<Entry>(l).ok())
        .collect();
    (entries, integrity)
}

/// Every entry as CSV, oldest first, for the owner to keep.
pub fn csv() -> String {
    later::settle();
    let text = std::fs::read_to_string(file()).unwrap_or_default();
    let mut out = String::from("time,event,from,to,words_from,text,why,request,task\n");
    for e in text
        .lines()
        .filter_map(|l| serde_json::from_str::<Entry>(l).ok())
    {
        let time = chrono::DateTime::from_timestamp_millis(e.at)
            .map(|t| t.to_rfc3339())
            .unwrap_or_default();
        let row = [
            time.as_str(),
            e.kind.label(),
            &e.from_name,
            &e.to_name,
            &e.trust,
            &e.text,
            &e.why,
            &e.request,
            &e.task,
        ]
        .map(audit::csv_cell)
        .join(",");
        out.push_str(&row);
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keychain::Lookup;

    fn entry(at: i64, prev: &str) -> String {
        serde_json::to_string(&Entry {
            at,
            kind: Kind::Task,
            from_name: "Maple".into(),
            to_name: "Quill".into(),
            text: "Draft the notes".into(),
            prev: prev.into(),
            ..Default::default()
        })
        .unwrap()
    }

    #[test]
    fn an_edited_or_shortened_trail_shows() {
        let a = entry(1, "");
        let b = entry(2, &audit::hash(&a));
        let c = entry(3, &audit::hash(&b));
        let head = Lookup::Found(audit::hash(&c));
        let all = [a.as_str(), b.as_str(), c.as_str()];
        assert_eq!(audit::check(&all, &head), Integrity::Intact);
        assert_eq!(audit::check(&all[..2], &head), Integrity::Truncated);
        let edited = b.replace("Quill", "Wren");
        assert_eq!(
            audit::check(&[&a, &edited, &c], &head),
            Integrity::Broken(3)
        );
    }
}
