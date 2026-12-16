//! What decides who may say yes and what a bot may do, as Trek itself left it.
//!
//! The bots, the paired phones, the permission settings and the threads' access levels are plain
//! files in Trek's data folder, and a program the owner runs can write there: a bot's own script
//! too, once it may run commands. So Trek keeps a list of its own of the facts in them that decide
//! anything ([`facts::Record`]), and the hash of that list where such a program can't write
//! (`crate::keychain::guards`). What a file says counts only where the list says the same; the
//! rest waits for the owner.
//!
//! The list is written by Trek alone, whenever one of those facts changes ([`Seals::put`]), and
//! read once, at launch ([`Seals::check`]), off the main thread. Each save goes: the copy, the
//! hash, the list. Cut short anywhere, one of the two files matches, and there's never a moment at
//! which an older list would do too.
//!
//! How much it holds is how well the hash is kept. On a released macOS build no other program can
//! write or delete it. Elsewhere (Windows, Linux, a macOS build without Trek's app identity)
//! a program of the same user that sets out to can change both: there it catches an edited or
//! restored file, not someone who knows what they're doing.

pub mod facts;

use crate::keychain::Lookup;
use facts::Record;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// Every name the seal is kept under.
pub const PREFIX: &str = "seal:";

/// The list, and the copy of it that serves when the first was changed.
const FILE: &str = "sealed.json";
const COPY: &str = "sealed-copy.json";
/// Where one that didn't match is kept, for whoever looks into it.
const DOUBTED: &str = "sealed-unmatched.json";

/// How long to wait before saving again what couldn't be, at first and at most.
const RETRY: Duration = Duration::from_secs(2);
const RETRY_MOST: Duration = Duration::from_secs(60);

/// Where the hash is kept.
pub trait Vault: Send + Sync {
    /// Never asks the owner anything.
    fn read(&self, account: &str) -> Lookup;
    /// The owner asked for it: macOS may ask them.
    fn unlock(&self, account: &str) -> Lookup;
    /// Over what's there, in one step.
    fn replace(&self, account: &str, value: &str) -> anyhow::Result<()>;
    fn delete(&self, account: &str);
}

/// The credential store.
struct Keychain;

impl Vault for Keychain {
    fn read(&self, account: &str) -> Lookup {
        crate::keychain::read(account)
    }
    fn unlock(&self, account: &str) -> Lookup {
        crate::keychain::unlock(account)
    }
    fn replace(&self, account: &str, value: &str) -> anyhow::Result<()> {
        crate::keychain::replace(account, value)
    }
    fn delete(&self, account: &str) {
        if let Err(e) = crate::keychain::delete(account) {
            tracing::warn!("seal: couldn't delete its hash: {e:#}");
        }
    }
}

/// An isolated process's stand-in for it: a file in its throwaway folder, so a second launch on
/// that folder finds what the first left, and the owner's items are never touched.
struct StandIn(PathBuf);

impl StandIn {
    fn all(&self) -> std::collections::BTreeMap<String, String> {
        std::fs::read(&self.0)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }
}

impl Vault for StandIn {
    fn read(&self, account: &str) -> Lookup {
        self.all()
            .remove(account)
            .map_or(Lookup::Missing, Lookup::Found)
    }
    fn unlock(&self, account: &str) -> Lookup {
        self.read(account)
    }
    fn replace(&self, account: &str, value: &str) -> anyhow::Result<()> {
        let mut all = self.all();
        all.insert(account.into(), value.into());
        Ok(trek_private::write(&self.0, &serde_json::to_vec(&all)?)?)
    }
    fn delete(&self, account: &str) {
        let mut all = self.all();
        if all.remove(account).is_none() {
            return;
        }
        let _ = serde_json::to_vec(&all).map(|b| trek_private::write(&self.0, &b));
    }
}

/// The store this process keeps the hash in.
pub fn vault(dir: &Path) -> Arc<dyn Vault> {
    match crate::paths::isolated() {
        true => Arc::new(StandIn(dir.join("seal-stand-in.json"))),
        false => Arc::new(Keychain),
    }
}

/// Why the list can't be believed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Doubt {
    /// The list isn't the one Trek last wrote: edited, or an older one put back.
    Changed,
    /// The list, or the hash of it, is gone, and Trek had kept one.
    Gone,
    /// The hash is there and can't be read: the credential store is locked, or said no.
    Locked,
    /// This isn't the owner's own data folder, and Trek never kept a list for it.
    Elsewhere,
}

/// What the check at launch came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// Not looked at yet: nothing in the files is believed or refused.
    Checking,
    /// The list is as Trek left it.
    Kept,
    /// Trek never kept one here: what the files say now is what it starts from.
    First,
    /// Nothing can be kept here (no credential store): Trek goes by the files alone, as it did
    /// before there was a list.
    Unsealed,
    Doubted(Doubt),
}

struct State {
    standing: Standing,
    record: Record,
    /// The same as this Trek knows it: without what another on this folder wrote since, so that
    /// what it has of old isn't taken for a change.
    view: Record,
    /// What was last read or written, and its hash: a second Trek on this folder may have written
    /// since, and only what changed here goes over that.
    base: Record,
    hash: String,
    /// Unpaired before the list was looked at.
    unpaired: Vec<String>,
    /// Not saved yet.
    dirty: bool,
    /// A thread is saving.
    writing: bool,
    /// The last save failed.
    failed: bool,
    /// The list was started by this Trek, where there was none.
    started: bool,
    /// The profile is being deleted: nothing more is written.
    closed: bool,
}

pub struct Seals {
    dir: PathBuf,
    vault: Arc<dyn Vault>,
    /// What the hash and the mark that there is one are kept as.
    names: [String; 2],
    /// Whether a folder with no list may be taken as it is.
    may_start: bool,
    state: Mutex<State>,
    changed: Condvar,
    /// Held while the hash is changed: none is written after [`Self::forget`].
    commit: Mutex<()>,
}

fn digest(bytes: &[u8]) -> String {
    use sha2::{Digest as _, Sha256};
    hex::encode(Sha256::digest(bytes))
}

/// The names the hash and the mark that there is one are kept under. The owner's own folder has
/// one pair, whatever it is or leads to: a link in its place must not be taken for a folder Trek
/// was never in. Any other folder has a pair of its own.
fn names(dir: &Path, own: bool) -> [String; 2] {
    let of = match own {
        true => "own".to_string(),
        false => {
            let whole = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
            digest(whole.to_string_lossy().as_bytes())[..16].to_string()
        }
    };
    [
        format!("{PREFIX}record:{of}"),
        format!("{PREFIX}begun:{of}"),
    ]
}

/// Put `bytes` at `path`, whatever is there: something that can't be written over (a folder another
/// program put in its place) is moved aside first.
pub fn write_over(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Ok(is) = path.symlink_metadata()
        && !is.is_file()
    {
        let aside = format!("aside-{}", uuid::Uuid::new_v4().simple());
        std::fs::rename(path, path.with_extension(aside))?;
    }
    trek_private::write(path, bytes)
}

/// A file of Trek's as it is, when it's a plain one of a size it could have: anything else in its
/// place (a pipe that never ends, say) is no file of Trek's.
pub fn read_plain(path: &Path) -> Option<Vec<u8>> {
    const MOST: u64 = 64 * 1024 * 1024;
    let is = std::fs::metadata(path).ok()?;
    if !is.is_file() || is.len() > MOST {
        return None;
    }
    std::fs::read(path).ok()
}

impl Seals {
    /// For `dir`, Trek's data folder, not looked at yet. `may_start`: with no list there, what the
    /// files say may be taken as it is (the owner's own folder, or a throwaway one).
    pub fn new(dir: &Path, vault: Arc<dyn Vault>, may_start: bool) -> Arc<Seals> {
        Seals::with(dir, vault, may_start, may_start)
    }

    /// `own`: it's the one folder the store's one pair of names is for.
    fn with(dir: &Path, vault: Arc<dyn Vault>, own: bool, may_start: bool) -> Arc<Seals> {
        Arc::new(Seals {
            dir: dir.to_path_buf(),
            vault,
            names: names(dir, own),
            may_start,
            state: Mutex::new(State {
                standing: Standing::Checking,
                record: Record::default(),
                view: Record::default(),
                base: Record::default(),
                hash: String::new(),
                unpaired: vec![],
                dirty: false,
                writing: false,
                failed: false,
                started: false,
                closed: false,
            }),
            changed: Condvar::new(),
            commit: Mutex::new(()),
        })
    }

    /// This process's, for its data folder.
    pub fn here() -> Arc<Seals> {
        let dir = crate::paths::data_dir();
        let own = crate::paths::isolated() || crate::paths::owners_own();
        // Off a Mac any program can start a list of its own anyway, so a data folder the owner
        // keeps somewhere else isn't asked about.
        Seals::with(
            &dir,
            vault(&dir),
            own,
            own || cfg!(not(target_os = "macos")),
        )
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn standing(&self) -> Standing {
        self.state().standing
    }

    /// What Trek last wrote, as far as it can be believed: while it's in doubt, only what was set
    /// up since.
    pub fn record(&self) -> Record {
        self.state().record.clone()
    }

    /// Wait until the list has been looked at, and on a first run until it's been started from the
    /// files. Never on the main thread.
    pub fn wait(&self) -> Standing {
        let mut s = self.state();
        while matches!(s.standing, Standing::Checking | Standing::First) {
            s = self.changed.wait(s).unwrap_or_else(PoisonError::into_inner);
        }
        s.standing
    }

    /// Look at the list: whether it's as Trek left it. Reads the credential store, so never on
    /// the main thread; asks the owner nothing.
    pub fn check(self: &Arc<Self>) -> Standing {
        let standing = self.look(false);
        self.landed();
        standing
    }

    /// [`Self::check`] again because the owner asked: macOS may ask them to let Trek read it.
    pub fn unlock(self: &Arc<Self>) -> Standing {
        let standing = self.look(true);
        self.landed();
        standing
    }

    /// Who called [`Self::look`] goes by what it found from here on: what's put after this is put
    /// over all of the list.
    pub fn landed(&self) {
        let mut s = self.state();
        s.view = s.record.clone();
    }

    /// [`Self::check`], or with `ask` [`Self::unlock`], for a caller that takes up what's found
    /// only later ([`Self::landed`]): until then what it puts is still over what it had, so that
    /// what it doesn't know of yet isn't taken for removed.
    pub fn look(self: &Arc<Self>, ask: bool) -> Standing {
        let (standing, record, hash, settle) = self.found(ask);
        match standing {
            Standing::Kept => {}
            other => tracing::info!("seal: {other:?}"),
        }
        let mut s = self.state();
        // Settled by the owner meanwhile: what they said stands.
        if s.standing != Standing::Checking && !matches!(s.standing, Standing::Doubted(_)) {
            return s.standing;
        }
        // What the owner set up while the list was in doubt is theirs as much as what's on it.
        let since = std::mem::replace(&mut s.record, record);
        s.view = since.clone();
        s.base = s.record.clone();
        s.hash = hash;
        if standing == Standing::Kept {
            s.record.add(since);
            let gone = std::mem::take(&mut s.unpaired);
            s.record.phones.retain(|p| !gone.contains(&p.id));
        } else if matches!(s.standing, Standing::Doubted(_))
            && matches!(standing, Standing::Doubted(_))
        {
            s.record = since;
        }
        // While it's in doubt the list stays as it is.
        let differs = standing == Standing::Kept && s.record != s.base;
        s.standing = standing;
        self.changed.notify_all();
        if settle || differs {
            self.save_soon(s);
        }
        standing
    }

    /// The list that `hash` is of, from either file, and whether both are it.
    fn list(&self, hash: &str) -> (Option<Record>, bool) {
        let files = [FILE, COPY].map(|f| read_plain(&self.dir.join(f)));
        let is = |b: &Option<Vec<u8>>| b.as_ref().is_some_and(|b| digest(b) == hash);
        let record = files
            .iter()
            .find(|b| is(b))
            .and_then(|b| serde_json::from_slice(b.as_ref()?).ok());
        (record, files.iter().all(is))
    }

    /// What's there: how it stands, the list and its hash, and whether it's to be written again (a
    /// save was cut short, or one of the two files was changed).
    fn found(&self, ask: bool) -> (Standing, Record, String, bool) {
        let without = |standing| (standing, Record::default(), String::new(), false);
        let doubted = |d| without(Standing::Doubted(d));
        let [account, begun] = &self.names;
        let any = [FILE, COPY]
            .iter()
            .any(|f| self.dir.join(f).symlink_metadata().is_ok());
        let read = |account: &str| match ask {
            true => self.vault.unlock(account),
            false => self.vault.read(account),
        };
        match read(account) {
            Lookup::Found(hash) => match self.list(&hash) {
                (Some(record), whole) => (Standing::Kept, record, hash, !whole),
                (None, _) if any => doubted(Doubt::Changed),
                (None, _) => doubted(Doubt::Gone),
            },
            Lookup::Locked => doubted(Doubt::Locked),
            Lookup::Missing => match read(begun) {
                Lookup::Locked => doubted(Doubt::Locked),
                Lookup::Found(_) => doubted(Doubt::Gone),
                // A list and no hash of it: deleted, or the folder came from another computer.
                // (The copy alone is as far as a first save got.)
                Lookup::Missing if self.dir.join(FILE).symlink_metadata().is_ok() => {
                    doubted(Doubt::Gone)
                }
                Lookup::Missing if !self.may_start => doubted(Doubt::Elsewhere),
                Lookup::Missing => without(Standing::First),
            },
        }
    }

    /// Change what Trek goes by, and save it soon, on a thread of its own. While the list hasn't
    /// been looked at, nothing is taken; while it's in doubt, or hasn't been started, nothing is
    /// saved until [`Self::settle`].
    pub fn put(self: &Arc<Self>, change: impl FnOnce(&mut Record)) {
        let mut s = self.state();
        if s.standing == Standing::Checking {
            return;
        }
        let knew = s.view.clone();
        change(&mut s.view);
        if s.view == knew {
            return;
        }
        let now = s.view.clone().over(&knew, &s.record);
        let changed = now != s.record;
        s.record = now;
        if changed && !matches!(s.standing, Standing::Doubted(_) | Standing::First) {
            self.save_soon(s);
        }
    }

    /// The owner unpaired phone `id`: it's off the list, also when that hasn't been looked at yet.
    pub fn unpaired(self: &Arc<Self>, id: &str) {
        {
            let mut s = self.state();
            if s.standing == Standing::Checking {
                s.unpaired.push(id.to_string());
                return;
            }
            // Also one that another Trek on this folder paired.
            if let Some(p) = s.record.phones.iter().find(|p| p.id == id).cloned()
                && !s.view.phones.contains(&p)
            {
                s.view.phones.push(p);
            }
        }
        self.put(|r| r.phones.retain(|p| p.id != id));
    }

    /// Go by `record` from here on: what the files say on a first run, or what the owner said is
    /// theirs after a doubt.
    pub fn settle(self: &Arc<Self>, record: Record) {
        let mut s = self.state();
        if let Standing::Doubted(d) = s.standing {
            tracing::info!("seal: settled by the owner ({d:?})");
            if let Some(b) = read_plain(&self.dir.join(FILE)) {
                let _ = trek_private::write(&self.dir.join(DOUBTED), &b);
            }
        }
        s.started = s.standing == Standing::First;
        s.standing = Standing::Kept;
        s.view = record.clone();
        s.record = record;
        self.changed.notify_all();
        self.save_soon(s);
    }

    /// Go by `record` for as long as this Trek runs, and write nothing: it isn't all there is (the
    /// threads couldn't be read).
    pub fn go_by(&self, record: Record) {
        let mut s = self.state();
        s.standing = Standing::Unsealed;
        s.view = record.clone();
        s.record = record;
        s.closed = true;
        self.changed.notify_all();
    }

    fn save_soon(self: &Arc<Self>, mut s: MutexGuard<'_, State>) {
        s.dirty = true;
        s.failed = false;
        if s.closed {
            return;
        }
        if s.writing {
            self.changed.notify_all();
            return;
        }
        s.writing = true;
        drop(s);
        let seals = self.clone();
        let spawned = std::thread::Builder::new()
            .name("trek-seal".into())
            .spawn(move || seals.save_all());
        if spawned.is_err() {
            self.state().writing = false;
        }
    }

    /// Save until there's nothing left to, trying again what couldn't be.
    fn save_all(self: Arc<Self>) {
        let mut wait = RETRY;
        loop {
            let record = {
                let mut s = self.state();
                if !s.dirty || s.closed {
                    s.writing = false;
                    self.changed.notify_all();
                    return;
                }
                s.dirty = false;
                s.record.clone()
            };
            let saved = self.save(&record);
            let mut s = self.state();
            let Err(e) = saved.and_then(|(now, hash, listed)| {
                // With another Trek's changes in it, and what was put here since. Also when the
                // list itself couldn't be written: what the hash is of is what was last saved.
                let mine = std::mem::take(&mut s.record);
                s.record = mine.over(&record, &now);
                s.base = now;
                s.hash = hash;
                listed
            }) else {
                if s.standing == Standing::Unsealed {
                    s.standing = Standing::Kept;
                }
                wait = RETRY;
                continue;
            };
            s.failed = true;
            s.dirty = true;
            self.changed.notify_all();
            tracing::warn!("seal: couldn't save: {e:#}");
            // Nothing was ever kept here, and nothing can be: it's as it was before there was a
            // list, until something changes.
            if s.started
                && s.hash.is_empty()
                && (self.names.iter()).all(|a| self.vault.read(a) == Lookup::Missing)
            {
                for f in [FILE, COPY] {
                    let _ = std::fs::remove_file(self.dir.join(f));
                }
                s.standing = Standing::Unsealed;
                s.dirty = false;
                s.writing = false;
                return;
            }
            // Waits for the next try, or for something new to save.
            let (mut s, _) = self
                .changed
                .wait_timeout_while(s, wait, |s| s.failed && !s.closed)
                .unwrap_or_else(PoisonError::into_inner);
            s.failed = false;
            wait = (wait * 2).min(RETRY_MOST);
        }
    }

    /// Save `record`: what was saved, its hash, and whether the list itself could be written.
    fn save(&self, record: &Record) -> anyhow::Result<(Record, String, anyhow::Result<()>)> {
        let [account, begun] = &self.names;
        let _commit = self.commit.lock().unwrap_or_else(PoisonError::into_inner);
        let (base, hash) = {
            let s = self.state();
            anyhow::ensure!(!s.closed, "the profile is being deleted");
            (s.base.clone(), s.hash.clone())
        };
        let mut record = record.clone();
        // The copy may be the only one that's right (a save was cut short): it's the list before
        // it's written over.
        if let Some(b) = read_plain(&self.dir.join(COPY))
            && digest(&b) == hash
            && read_plain(&self.dir.join(FILE)).is_none_or(|f| f != b)
        {
            let _ = write_over(&self.dir.join(FILE), &b);
        }
        // Another Trek on this folder has saved since: what it changed and this one didn't stays.
        if let Lookup::Found(now) = self.vault.read(account)
            && !hash.is_empty()
            && now != hash
            && let (Some(theirs), _) = self.list(&now)
        {
            record = record.over(&base, &theirs);
        }
        let bytes = serde_json::to_vec(&record)?;
        let new = digest(&bytes);
        let copied = write_over(&self.dir.join(COPY), &bytes);
        // Also when that failed: better that the next start matches nothing, and asks, than that
        // it goes by what the owner has changed since.
        self.vault.replace(account, &new)?;
        if self.vault.read(begun).found().is_none() {
            let _ = self.vault.replace(begun, "1");
        }
        if let Err(e) = copied {
            tracing::warn!("seal: couldn't write the copy: {e}");
        }
        let listed = write_over(&self.dir.join(FILE), &bytes);
        Ok((record, new, listed.map_err(Into::into)))
    }

    /// Wait until what changed is saved, at most `most`: for quitting.
    pub fn flush(&self, most: Duration) {
        let until = Instant::now() + most;
        let mut s = self.state();
        while s.writing && !s.failed {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return;
            }
            s = self
                .changed
                .wait_timeout(s, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    /// "Delete all Trek data": nothing more is written, and the hash goes. What's still there.
    pub fn forget(&self) -> Vec<String> {
        self.state().closed = true;
        self.changed.notify_all();
        self.flush(Duration::from_secs(2));
        let _commit = self.commit.lock().unwrap_or_else(PoisonError::into_inner);
        self.names.iter().for_each(|a| self.vault.delete(a));
        (self.names.iter())
            .filter(|a| self.vault.read(a) != Lookup::Missing)
            .cloned()
            .collect()
    }
}

#[cfg(test)]
mod tests;
