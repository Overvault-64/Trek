//! A copy in memory of the few entries the window's thread needs at hand: bots' keys and where
//! they answer, Muse's keys, and the key the user's grants are sealed with. The store can take
//! seconds to answer, so each is read once, off that thread ([`read`]), and [`at_hand`] answers
//! from then on. What's in these was in memory already, for what's cut from all that leaves Trek
//! (`session_secrets`), except the grants' key, which is Trek's own.
//!
//! A change is made here at once ([`set`]) and in the store by [`save`], off that thread. Two
//! changes in a row can't end with the older one saved: `save` writes what's here when it runs.

use super::Lookup;
use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

struct Copy {
    now: Lookup,
    /// The store has it too.
    saved: bool,
}

static COPIES: Mutex<BTreeMap<String, Copy>> = Mutex::new(BTreeMap::new());

fn copies() -> MutexGuard<'static, BTreeMap<String, Copy>> {
    COPIES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `account`, from memory alone; `None` when it hasn't been read yet.
pub fn at_hand(account: &str) -> Option<Lookup> {
    copies().get(account).map(|c| c.now.clone())
}

/// `account`, from memory, or from the store the first time: off the window's thread.
pub fn read(account: &str) -> Lookup {
    if let Some(found) = at_hand(account) {
        return found;
    }
    let found = super::read(account);
    // Changed while it was read: that's what it is now.
    copies()
        .entry(account.to_string())
        .or_insert(Copy {
            now: found,
            saved: true,
        })
        .now
        .clone()
}

/// Bring `account` to hand: as [`read`], and one that was locked is asked for again, as it may have
/// been unlocked since (the login keychain, or the item's own access). Off the window's thread.
pub fn fetch(account: &str) -> Lookup {
    match at_hand(account) {
        Some(Lookup::Locked) => read_again(account),
        _ => read(account),
    }
}

/// There's no `account` in the store, as it's for something just made: nobody has to ask.
pub fn none_yet(account: &str) {
    copies().entry(account.to_string()).or_insert(Copy {
        now: Lookup::Missing,
        saved: true,
    });
}

/// `account` from the store, whatever is in memory, unless a change of it waits to be saved: for
/// one another Trek may have changed since. Off the window's thread.
pub fn read_again(account: &str) -> Lookup {
    let found = super::read(account);
    let mut copies = copies();
    let copy = copies.entry(account.to_string()).or_insert(Copy {
        now: Lookup::Missing,
        saved: true,
    });
    if copy.saved {
        copy.now = found;
    }
    copy.now.clone()
}

/// From now on `account` is `value`, or gone (`None`, or an empty one, which the store reads as
/// none). The store has it once [`save`] has run.
pub fn set(account: &str, value: Option<&str>) {
    let now = match value {
        None | Some("") => Lookup::Missing,
        Some(v) => Lookup::Found(v.to_string()),
    };
    copies().insert(account.to_string(), Copy { now, saved: false });
}

/// Bring the store up to what [`set`] said last: off the window's thread. One that can't be saved
/// is forgotten here, so what's read next is what the store has.
pub fn save(account: &str) -> anyhow::Result<()> {
    let now = match copies().get(account) {
        Some(copy) if !copy.saved => copy.now.clone(),
        _ => return Ok(()),
    };
    let done = match &now {
        Lookup::Found(value) => super::write(account, value),
        _ => super::delete(account),
    };
    let mut copies = copies();
    // Changed again meanwhile: another `save` is on its way for that.
    if copies.get(account).is_some_and(|c| c.now == now) {
        match done {
            Ok(()) => copies
                .get_mut(account)
                .into_iter()
                .for_each(|c| c.saved = true),
            Err(_) => drop(copies.remove(account)),
        }
    }
    done
}

/// The store's `account` was read, written or deleted past this copy: it follows, unless a change
/// of its own waits to be saved.
pub(super) fn follow(account: &str, now: Lookup) {
    if let Some(copy) = copies().get_mut(account).filter(|c| c.saved) {
        copy.now = now;
    }
}

/// Forget the copies of accounts that start with `prefix` (what stands for another build).
pub(super) fn forget(prefix: &str) {
    copies().retain(|account, _| !account.starts_with(prefix));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn isolated() {
        crate::paths::isolate(std::env::temp_dir().join("trek-keychain-copy-tests"));
    }

    #[test]
    fn it_is_read_once_and_then_at_hand() {
        isolated();
        super::super::write("copy-once", "a").unwrap();
        assert_eq!(at_hand("copy-once"), None);
        assert_eq!(read("copy-once"), Lookup::Found("a".into()));
        assert_eq!(at_hand("copy-once"), Some(Lookup::Found("a".into())));
        // Changed in the store by what doesn't know of the copy: it follows.
        super::super::write("copy-once", "b").unwrap();
        assert_eq!(at_hand("copy-once"), Some(Lookup::Found("b".into())));
        super::super::delete("copy-once").unwrap();
        assert_eq!(at_hand("copy-once"), Some(Lookup::Missing));
    }

    #[test]
    fn a_change_is_here_at_once_and_the_last_one_is_saved() {
        isolated();
        set("copy-change", Some("first"));
        assert_eq!(at_hand("copy-change"), Some(Lookup::Found("first".into())));
        assert_eq!(super::super::read("copy-change"), Lookup::Missing);
        // Reading past it, before it's saved, doesn't undo it.
        assert_eq!(at_hand("copy-change"), Some(Lookup::Found("first".into())));
        assert_eq!(
            read_again("copy-change"),
            Lookup::Found("first".into()),
            "what waits to be saved stands"
        );
        set("copy-change", None);
        set("copy-change", Some("last"));
        for _ in 0..3 {
            save("copy-change").unwrap();
        }
        assert_eq!(
            super::super::read("copy-change"),
            Lookup::Found("last".into())
        );
        set("copy-change", None);
        save("copy-change").unwrap();
        assert_eq!(super::super::read("copy-change"), Lookup::Missing);
    }

    #[test]
    fn one_another_build_saved_is_locked_until_its_allowed() {
        isolated();
        super::super::plant_locked("copy-locked", "theirs");
        assert!(read("copy-locked").is_locked());
        assert!(at_hand("copy-locked").unwrap().is_locked());
        assert!(fetch("copy-locked").is_locked(), "asked again, still so");
        super::super::unlock("copy-locked");
        assert_eq!(at_hand("copy-locked"), Some(Lookup::Found("theirs".into())));
    }
}
