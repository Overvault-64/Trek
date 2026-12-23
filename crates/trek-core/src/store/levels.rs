//! The threads' access levels against Trek's own list (`crate::seal`): the database is a file any
//! program of the user's can write, and a thread at Full access in it would run anything unasked.
//! Once the list is known ([`Store::keep_levels`]), a row that says more than it does reads as
//! asking for everything, and what Trek itself saves goes on the list.

use super::*;
use crate::seal::facts::Threads;
use std::collections::BTreeMap;

struct Kept {
    allowed: Threads,
    /// Rows that say more than the list: what they say, left in the database until the owner
    /// decides.
    held: BTreeMap<String, HandHolding>,
    keep: Box<dyn Fn(&Threads) + Send>,
}

#[derive(Clone, Default)]
pub(super) struct Levels(Arc<Mutex<Option<Kept>>>);

fn held_for_muse(t: &Thread) -> bool {
    t.from_muse && !t.muse_allowed
}

impl Levels {
    /// `t` as it may run, whatever its row says.
    pub(super) fn read(&self, mut t: Thread) -> Thread {
        let kept = lock(&self.0);
        let Some(k) = kept.as_ref() else { return t };
        if k.allowed.muse.contains(&t.id) && !held_for_muse(&t) {
            (t.from_muse, t.muse_allowed) = (true, false);
            t.hand_holding = crate::bots::access::Access::safe().level();
        } else if !k.allowed.allows(&t.id, t.hand_holding) {
            t.hand_holding = HandHolding::Supervised;
        }
        t
    }

    /// `t` as its row is to be: Trek saves it, so its level goes on the list, but one that waits
    /// for the owner keeps what it said.
    pub(super) fn write<'a>(&self, t: &'a Thread) -> std::borrow::Cow<'a, Thread> {
        use std::borrow::Cow;
        let mut kept = lock(&self.0);
        let Some(k) = kept.as_mut() else {
            return Cow::Borrowed(t);
        };
        // (Anything but what it reads as is the owner's own choice.)
        if t.hand_holding == HandHolding::Supervised
            && let Some(said) = k.held.get(&t.id)
        {
            let mut row = t.clone();
            row.hand_holding = *said;
            return Cow::Owned(row);
        }
        k.held.remove(&t.id);
        let before = k.allowed.clone();
        k.allowed.set(&t.id, t.hand_holding, held_for_muse(t));
        if k.allowed != before {
            (k.keep)(&k.allowed);
        }
        Cow::Borrowed(t)
    }
}

impl Store {
    /// What the rows say, believed or not.
    pub fn levels_on_disk(&self) -> Result<Threads> {
        let mut out = Threads::default();
        self.with(|c| {
            let mut st = c.prepare(
                "SELECT id, hand_holding, from_muse <> 0 AND muse_allowed = 0 FROM threads
                 WHERE hand_holding IN ('auto', 'full-access') OR from_muse <> 0",
            )?;
            let mut rows = st.query([])?;
            while let Some(r) = rows.next()? {
                // One that can't be read is in no list, and gets no level from being here.
                if let (Ok(id), Ok(level), Ok(held)) =
                    (r.get::<_, String>(0), r.get::<_, String>(1), r.get(2))
                {
                    out.set(&id, enum_from(&level), held);
                }
            }
            Ok(())
        })?;
        Ok(out)
    }

    /// Hold the threads to `allowed` from now on. `keep` gets the list whenever Trek changes it
    /// (with the database in use: it must be quick). Says how many rows say more than it, and
    /// wait for [`Self::allow_held_levels`] or [`Self::drop_held_levels`].
    pub fn keep_levels(
        &self,
        mut allowed: Threads,
        keep: impl Fn(&Threads) + Send + 'static,
    ) -> Result<usize> {
        let disk = self.levels_on_disk()?;
        // A thread that's gone has no say.
        let there: HashSet<String> = self.with(|c| {
            let mut st = c.prepare("SELECT id FROM threads")?;
            whole(st.query_map([], |r| r.get(0))?, "a thread's id")
        })?;
        for set in [&mut allowed.auto, &mut allowed.full, &mut allowed.muse] {
            set.retain(|id| there.contains(id));
        }
        // Lowered since the list was last saved: the list isn't to let it up again.
        let was = allowed.clone();
        for id in &was.full {
            if !disk.full.contains(id) {
                allowed.full.remove(id);
                if disk.auto.contains(id) {
                    allowed.auto.insert(id.clone());
                }
            }
        }
        (allowed.auto).retain(|id| disk.auto.contains(id) || disk.full.contains(id));
        if allowed != was {
            keep(&allowed);
        }
        let rows = (disk.auto.iter().map(|id| (id, HandHolding::Auto)))
            .chain(disk.full.iter().map(|id| (id, HandHolding::FullAccess)));
        let held: BTreeMap<String, HandHolding> = rows
            .filter(|(id, level)| !allowed.muse.contains(*id) && !allowed.allows(id, *level))
            .map(|(id, level)| (id.clone(), level))
            .collect();
        let n = held.len();
        *lock(&self.levels.0) = Some(Kept {
            allowed,
            held,
            keep: Box::new(keep),
        });
        Ok(n)
    }

    /// The list as it is now.
    pub fn allowed_levels(&self) -> Threads {
        lock(&self.levels.0)
            .as_ref()
            .map(|k| k.allowed.clone())
            .unwrap_or_default()
    }

    /// How many threads wait for the owner, and the titles of a few.
    pub fn held_levels(&self) -> (usize, Vec<String>) {
        let ids: Vec<String> = lock(&self.levels.0)
            .as_ref()
            .map(|k| k.held.keys().cloned().collect())
            .unwrap_or_default();
        let some = ids.iter().rev().take(3);
        let titles = some
            .filter_map(|id| Some(self.thread(id).ok()??.title))
            .collect();
        (ids.len(), titles)
    }

    /// Whether any waits.
    pub fn holds_levels(&self) -> bool {
        (lock(&self.levels.0).as_ref()).is_some_and(|k| !k.held.is_empty())
    }

    /// Threads `ids` are deleted: a row of one that's put back says nothing any more.
    pub(super) fn forget_levels(&self, ids: &[String]) {
        let mut kept = lock(&self.levels.0);
        let Some(k) = kept.as_mut() else { return };
        k.held.retain(|id, _| !ids.contains(id));
        let before = k.allowed.clone();
        for set in [
            &mut k.allowed.auto,
            &mut k.allowed.full,
            &mut k.allowed.muse,
        ] {
            set.retain(|id| !ids.contains(id));
        }
        if k.allowed != before {
            (k.keep)(&k.allowed);
        }
    }

    /// The owner says what those rows say is theirs: they run at it again.
    pub fn allow_held_levels(&self) {
        let mut kept = lock(&self.levels.0);
        let Some(k) = kept.as_mut() else { return };
        for (id, level) in std::mem::take(&mut k.held) {
            k.allowed.set(&id, level, false);
        }
        (k.keep)(&k.allowed);
    }

    /// They ask from now on, and their rows say so.
    pub fn drop_held_levels(&self) -> Result<()> {
        let held = match lock(&self.levels.0).as_mut() {
            Some(k) => std::mem::take(&mut k.held),
            None => return Ok(()),
        };
        for id in held.keys() {
            if let Some(t) = self.thread(id)? {
                self.save_thread(&t)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &Store, level: HandHolding) -> Thread {
        let mut t = s
            .create_thread(None, AgentId::ClaudeCode, None, Effort::default(), level)
            .unwrap();
        t.title = "A thread".into();
        s.save_thread(&t).unwrap();
        t
    }

    /// What another program does to the file.
    fn tamper(s: &Store, id: &str, set: &str) {
        s.with(|c| {
            c.execute(&format!("UPDATE threads SET {set} WHERE id = ?1"), [id])
                .map(drop)
        })
        .unwrap();
    }

    fn row(s: &Store, id: &str) -> String {
        s.with(|c| {
            c.query_row(
                "SELECT hand_holding FROM threads WHERE id = ?1",
                [id],
                |r| r.get(0),
            )
        })
        .unwrap()
    }

    #[test]
    fn a_level_raised_in_the_database_asks_until_the_owner_says() {
        let s = Store::in_memory().unwrap();
        let (mine, theirs) = (at(&s, HandHolding::Auto), at(&s, HandHolding::Supervised));
        let allowed = s.levels_on_disk().unwrap();
        tamper(&s, &theirs.id, "hand_holding = 'full-access'");
        assert_eq!(s.keep_levels(allowed, |_| {}).unwrap(), 1);
        let level = |id: &str| s.thread(id).unwrap().unwrap().hand_holding;
        assert_eq!(level(&mine.id), HandHolding::Auto);
        assert_eq!(level(&theirs.id), HandHolding::Supervised);
        assert_eq!(s.held_levels(), (1, vec!["A thread".into()]));

        // Saving it for something else neither vouches for it nor loses what it said.
        s.update_thread(&theirs.id, |t| t.title = "Renamed".into())
            .unwrap();
        assert_eq!(row(&s, &theirs.id), "full-access");
        assert_eq!(level(&theirs.id), HandHolding::Supervised);

        s.allow_held_levels();
        assert_eq!(level(&theirs.id), HandHolding::FullAccess);
        assert_eq!(s.held_levels().0, 0);

        // One that's deleted waits for nobody.
        let gone = at(&s, HandHolding::FullAccess);
        assert_eq!(s.keep_levels(Threads::default(), |_| {}).unwrap(), 3);
        s.delete_thread(&gone.id).unwrap();
        assert_eq!(s.held_levels().0, 2);
        assert!(s.holds_levels());
        // And one that ran unasked is off the list, so its row put back waits like any other.
        s.delete_thread(&theirs.id).unwrap();
        assert!(!s.allowed_levels().full.contains(&theirs.id));
    }

    #[test]
    fn what_the_owner_sets_on_a_thread_that_waits_is_the_answer() {
        let s = Store::in_memory().unwrap();
        let t = at(&s, HandHolding::FullAccess);
        assert_eq!(s.keep_levels(Threads::default(), |_| {}).unwrap(), 1);
        s.update_thread(&t.id, |t| t.hand_holding = HandHolding::AutoAcceptEdits)
            .unwrap();
        assert_eq!(s.held_levels().0, 0);
        let now = s.thread(&t.id).unwrap().unwrap().hand_holding;
        assert_eq!(now, HandHolding::AutoAcceptEdits);
        assert!(s.allowed_levels().full.is_empty());
    }

    #[test]
    fn a_thread_lowered_while_the_list_was_away_comes_off_it() {
        let s = Store::in_memory().unwrap();
        let (a, b) = (at(&s, HandHolding::Auto), at(&s, HandHolding::Supervised));
        let mut had = Threads::default();
        had.set(&a.id, HandHolding::FullAccess, false);
        had.set(&b.id, HandHolding::FullAccess, false);
        let told = Arc::new(Mutex::new(vec![]));
        let hears = told.clone();
        let keep = move |l: &Threads| hears.lock().unwrap().push(l.clone());
        assert_eq!(s.keep_levels(had, keep).unwrap(), 0);
        let mut now = Threads::default();
        now.set(&a.id, HandHolding::Auto, false);
        assert_eq!(s.allowed_levels(), now);
        assert_eq!(*told.lock().unwrap(), [now]);
    }

    #[test]
    fn a_level_changed_while_trek_runs_isnt_taken_for_its_own() {
        let s = Store::in_memory().unwrap();
        let t = at(&s, HandHolding::Supervised);
        s.keep_levels(Threads::default(), |_| {}).unwrap();
        tamper(&s, &t.id, "hand_holding = 'auto'");
        s.update_thread(&t.id, |t| t.title = "Renamed".into())
            .unwrap();
        assert!(s.allowed_levels().auto.is_empty());
        assert_eq!(row(&s, &t.id), "supervised");
    }

    #[test]
    fn what_trek_sets_goes_on_the_list() {
        let s = Store::in_memory().unwrap();
        let told = Arc::new(Mutex::new(vec![]));
        let t = at(&s, HandHolding::Supervised);
        let hears = told.clone();
        s.keep_levels(Threads::default(), move |l| {
            hears.lock().unwrap().push(l.clone())
        })
        .unwrap();
        let set = |level| s.update_thread(&t.id, |t| t.hand_holding = level).unwrap();
        set(HandHolding::FullAccess);
        set(HandHolding::FullAccess);
        assert_eq!(told.lock().unwrap().len(), 1, "once");
        assert!(told.lock().unwrap()[0].full.contains(&t.id));
        set(HandHolding::AutoAcceptEdits);
        assert_eq!(*told.lock().unwrap().last().unwrap(), Threads::default());
    }

    #[test]
    fn asking_again_is_written_down() {
        let s = Store::in_memory().unwrap();
        let t = at(&s, HandHolding::Auto);
        assert_eq!(s.keep_levels(Threads::default(), |_| {}).unwrap(), 1);
        s.drop_held_levels().unwrap();
        assert_eq!(row(&s, &t.id), "supervised");
        assert_eq!(s.held_levels().0, 0);
    }

    #[test]
    fn a_thread_muse_started_stays_held_for_it() {
        let s = Store::in_memory().unwrap();
        let mut t = at(&s, HandHolding::Supervised);
        t.from_muse = true;
        s.save_thread(&t).unwrap();
        let allowed = s.levels_on_disk().unwrap();
        assert!(allowed.muse.contains(&t.id));
        s.keep_levels(allowed, |_| {}).unwrap();
        for set in [
            "from_muse = 0, hand_holding = 'full-access'",
            "from_muse = 1, muse_allowed = 1, hand_holding = 'auto'",
        ] {
            tamper(&s, &t.id, set);
            let now = s.thread(&t.id).unwrap().unwrap();
            assert!(now.from_muse && !now.muse_allowed, "{set}");
            assert_eq!(now.hand_holding, HandHolding::Supervised, "{set}");
        }
        // The owner lets it go.
        s.update_thread(&t.id, |t| t.muse_allowed = true).unwrap();
        assert!(s.allowed_levels().muse.is_empty());
    }
}
