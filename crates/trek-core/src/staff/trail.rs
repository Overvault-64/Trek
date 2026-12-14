//! The staff's trail: `<data>/bots/staff/bus.jsonl`, one JSON line for everything that went
//! between staff bots, and everything that was refused, held or allowed on the way
//! (`super::bus`). Kept as the connections' log is (`crate::secrets::audit`): private, each line
//! carrying the hash of the one before, the newest line's hash in the Keychain, secrets taken
//! out, a year kept, never sent anywhere.

use crate::secrets::audit::{self, Integrity};
use serde::{Deserialize, Serialize};
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::Mutex;

/// The Keychain's name for the newest line's hash.
pub const HEAD_ACCOUNT: &str = "audit:staff";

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
        }
    }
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
    /// The bots' ids and their names as they were. The owner is "you", Trek "trek".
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
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// Why it was refused, held or failed.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub why: String,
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

/// One writer at a time, in this process.
static WRITING: Mutex<()> = Mutex::new(());

/// Add `entry` (its `at`, when unset, and `prev` are filled in), secrets taken out.
pub fn append(mut entry: Entry) -> std::io::Result<()> {
    let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    trek_private::create_dir(&dir())?;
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
    let known = crate::session_secrets::known();
    for text in [&mut entry.text, &mut entry.why] {
        crate::session_secrets::scrub_string(text, &known);
        if text.chars().count() > TEXT_KEPT {
            *text = text.chars().take(TEXT_KEPT).collect::<String>() + "…";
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
    let _ = crate::keychain::write(HEAD_ACCOUNT, &audit::hash(&line));
    Ok(())
}

/// The newest `limit` entries, newest first, and whether the trail holds together.
pub fn read(limit: usize) -> (Vec<Entry>, Integrity) {
    // Never between a line and its hash.
    let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let text = std::fs::read_to_string(file()).unwrap_or_default();
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let integrity = audit::check(&lines, &crate::keychain::read(HEAD_ACCOUNT));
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
