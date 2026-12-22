//! Which threads were deleted: what's kept for a thread goes when the thread was deleted, and stays
//! when it only can't be found, as when its row is damaged. A deletion takes everything of the
//! thread's in one transaction and leaves its id in `done_once`, for what's saved late or was kept
//! by its id elsewhere. Threads deleted before Trek noted it left nothing: every launch cleared
//! what had no thread.

use super::{Item, Store, whole};
use anyhow::Result;
use rusqlite::{Connection, params};
use std::path::{Path, PathBuf};

/// What a deleted thread's id has before it in `done_once`.
const NOTE: &str = "deleted:";

/// The ids of deleted threads, as a subquery. (A range, so that the key's index answers it.)
pub(super) const DELETED: &str =
    "(SELECT substr(key, 9) FROM done_once WHERE key >= 'deleted:' AND key < 'deleted;')";

/// Everything kept by a thread's id, its own row aside.
const OF_A_THREAD: &[&str] = &[
    "items",
    "checkpoints",
    "tool_lines",
    "told_notes",
    "reviews",
    "review_notes",
    "pr_checks",
    "token_usage",
    "turn_stops",
    "waits",
    "sub_logs",
    "sub_log_items",
    "interrupted_turns",
    "awaited_threads",
];

/// Delete what's kept of thread `id`, its own row aside.
pub(super) fn clear(c: &Connection, id: &str) -> rusqlite::Result<()> {
    for table in OF_A_THREAD {
        c.execute(&format!("DELETE FROM {table} WHERE thread_id = ?1"), [id])?;
    }
    c.execute(
        "DELETE FROM wakes WHERE child_id = ?1 OR parent_id = ?1",
        [id],
    )?;
    c.execute(
        "DELETE FROM unsent_messages WHERE substr(key, -length(?1)) = ?1",
        [id],
    )?;
    Ok(())
}

/// Thread `id` is deleted, or went into another.
pub(super) fn note(c: &Connection, id: &str) -> rusqlite::Result<()> {
    c.execute(
        "INSERT OR IGNORE INTO done_once (key) VALUES (?1)",
        [format!("{NOTE}{id}")],
    )?;
    Ok(())
}

impl Store {
    /// Whether what's kept for thread `id`, which no list has, may go: it was deleted, or it's put
    /// away and whoever asks keeps nothing for those. Not when it's saved and can't be read, nor
    /// when nothing says what became of it.
    pub fn may_forget(&self, id: &str) -> bool {
        matches!(self.thread(id), Ok(Some(_))) || self.was_deleted(id)
    }

    /// Whether the user deleted thread `id`, an imported one included.
    pub fn was_deleted(&self, id: &str) -> bool {
        match self.thread(id) {
            Ok(Some(t)) => t.import_hidden.as_deref() == Some(crate::import::REMOVED),
            Ok(None) => self.done_once(&format!("{NOTE}{id}")).unwrap_or(false),
            Err(_) => false,
        }
    }

    /// Delete imported thread `id`: Trek's copy of it and all that was kept for it. Its row stays,
    /// put away for good and without its title, so that no import brings it back from the agent's
    /// own history. Its search entries go with the next `prune_search`.
    pub fn remove_imported(&self, id: &str) -> Result<()> {
        self.may_remove_items()?;
        self.with(|c| {
            let tx = c.unchecked_transaction()?;
            clear(&tx, id)?;
            tx.execute(
                "UPDATE threads SET archived_at = ?2, import_hidden = ?3, title = '', imported_title = NULL WHERE id = ?1",
                params![id, super::now_ms(), crate::import::REMOVED],
            )?;
            tx.commit()
        })?;
        if let Some(logs) = &self.logs {
            super::lock(logs).forget(id);
        }
        Ok(())
    }

    /// The pictures sent in threads `ids`, or waiting there to be, that are in `folder`: where Trek
    /// saves the ones it makes (pasted pictures, snapshots, photos). Never one the user attached
    /// from a folder of their own. To be asked before the threads are deleted.
    pub fn pictures_of(&self, ids: &[String], folder: &Path) -> Result<Vec<PathBuf>> {
        let named: Vec<String> = self.with(|c| {
            let mut sent = c.prepare_cached(
                "SELECT data FROM items WHERE thread_id = ?1 AND substr(data, 1, 14) = '{\"kind\":\"user\"'",
            )?;
            let mut waiting = c.prepare_cached(
                "SELECT images FROM unsent_messages WHERE substr(key, -length(?1)) = ?1",
            )?;
            let mut out = vec![];
            for id in ids {
                let rows = sent.query_map([id], |r| r.get::<_, String>(0))?;
                for data in whole::<_, _, Vec<_>>(rows, "a message")? {
                    if let Ok(Item::User { images, .. }) = serde_json::from_str(&data) {
                        out.extend(images);
                    }
                }
                let rows = waiting.query_map([id], |r| r.get::<_, String>(0))?;
                for images in whole::<_, _, Vec<_>>(rows, "an unsent message")? {
                    out.extend(serde_json::from_str::<Vec<String>>(&images).unwrap_or_default());
                }
            }
            Ok(out)
        })?;
        let mut pictures: Vec<PathBuf> = named.into_iter().map(PathBuf::from).collect();
        pictures.retain(|p| p.parent() == Some(folder) && p.file_name().is_some());
        pictures.sort();
        pictures.dedup();
        Ok(pictures)
    }

    /// Those of `pictures` that no message saved or waiting names any more, by their file names:
    /// a fork, or a thread the picture was sent in as well, still shows it. Reads every message, so
    /// off the main thread.
    pub fn unnamed(&self, pictures: Vec<PathBuf>) -> Result<Vec<PathBuf>> {
        let Some(folder) = (pictures.first())
            .and_then(|p| p.parent()?.file_name())
            .map(|f| f.to_string_lossy().into_owned())
        else {
            return Ok(vec![]);
        };
        // As JSON has it.
        let name = |p: &PathBuf| {
            let name = p.file_name().unwrap_or_default().to_string_lossy();
            let text = serde_json::Value::from(name.as_ref()).to_string();
            text.trim_matches('"').to_string()
        };
        let mut left: Vec<(String, PathBuf)> =
            pictures.into_iter().map(|p| (name(&p), p)).collect();
        self.reading(|c| {
            for sql in [
                "SELECT data FROM items WHERE instr(data, ?1) > 0",
                "SELECT text || images FROM unsent_messages WHERE instr(text || images, ?1) > 0",
            ] {
                let mut st = c.prepare(sql)?;
                let mut rows = st.query([&folder])?;
                while let Some(r) = rows.next()? {
                    let bytes = r.get_ref(0)?.as_bytes().unwrap_or_default();
                    let text = String::from_utf8_lossy(bytes);
                    left.retain(|(name, _)| !text.contains(name.as_str()));
                }
            }
            Ok(())
        })?;
        Ok(left.into_iter().map(|(_, p)| p).collect())
    }
}
