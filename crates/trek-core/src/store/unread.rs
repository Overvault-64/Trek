//! Rows that can't be read: a damaged disk, another program or a newer Trek left something in one
//! that isn't what its column holds. The others are read all the same. The row stays in the
//! database as it is, the log says which it was (never what's in it), and the user hears once of
//! what is theirs and missing.

use super::{Store, lock};
use anyhow::Result;
use rusqlite::{MappedRows, Row};
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

/// What of the user's can be missing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Lost {
    Thread,
    Project,
    Message,
    /// The comments on a review, not sent yet.
    Comments,
}

impl Lost {
    fn name(self) -> &'static str {
        match self {
            Lost::Thread => "thread",
            Lost::Project => "project",
            Lost::Message => "message",
            Lost::Comments => "set of review comments",
        }
    }

    fn many(self, n: usize) -> String {
        match (self, n) {
            (_, 1) => format!("1 saved {}", self.name()),
            (Lost::Comments, _) => format!("{n} saved sets of review comments"),
            _ => format!("{n} saved {}s", self.name()),
        }
    }
}

/// What this run couldn't read, by id.
pub(super) type Missing = Arc<Mutex<BTreeSet<(Lost, String)>>>;

/// Say `line` in the log, once a run: the lists are read again and again.
fn log_once(line: String) {
    static SAID: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
    let mut said = lock(&SAID);
    if said.len() < 1000 && !said.contains(&line) {
        tracing::warn!("{line}");
        said.insert(line);
    }
}

/// Whether `e` is about one value in a row, and not the database itself. Which column, without
/// what's in it: other errors of this kind may quote it.
fn of_a_value(e: &rusqlite::Error) -> Option<String> {
    use rusqlite::Error::*;
    match e {
        InvalidColumnType(_, name, kind) => Some(format!("its {name} is {kind}")),
        FromSqlConversionFailure(..) | IntegralValueOutOfRange(..) | Utf8Error(..) => {
            Some("a value in it isn't what Trek saves".into())
        }
        _ => None,
    }
}

pub(super) fn is_of_a_value(e: &rusqlite::Error) -> bool {
    of_a_value(e).is_some()
}

/// The text in column `i`, or nothing where the column holds something else: for a row whose being
/// there says something by itself.
pub(super) fn or_empty(row: &Row, i: usize) -> rusqlite::Result<String> {
    match row.get(i) {
        Err(e) if is_of_a_value(&e) => Ok(String::new()),
        text => text,
    }
}

/// What `e` says, without anything out of the database.
pub(super) fn kind(e: &anyhow::Error) -> String {
    match e.downcast_ref::<rusqlite::Error>().map(of_a_value) {
        Some(Some(why)) => why,
        _ => format!("{e:#}"),
    }
}

/// All of `rows` that can be read, for a list the user doesn't see as such. `what` is one of them,
/// for the log.
pub(super) fn whole<T, F, C>(rows: MappedRows<'_, F>, what: &str) -> rusqlite::Result<C>
where
    F: FnMut(&Row<'_>) -> rusqlite::Result<T>,
    C: FromIterator<T>,
{
    rows.filter_map(|row| match row {
        Err(e) => match of_a_value(&e) {
            Some(why) => {
                log_once(format!("{what} in the database is left out: {why}"));
                None
            }
            None => Some(Err(e)),
        },
        row => Some(row),
    })
    .collect()
}

impl Store {
    /// All of `rows` that can be read, for a list of the user's own things. Their first column is
    /// an id.
    pub(super) fn readable<T>(
        &self,
        mut rows: rusqlite::Rows,
        what: Lost,
        read: impl Fn(&Row) -> rusqlite::Result<T>,
    ) -> rusqlite::Result<Vec<T>> {
        let mut out = vec![];
        while let Some(row) = rows.next()? {
            match read(row) {
                Ok(value) => out.push(value),
                Err(e) => {
                    let why = of_a_value(&e).ok_or(e)?;
                    self.left_out(what, &row.get::<_, String>(0).unwrap_or_default(), &why);
                }
            }
        }
        Ok(out)
    }

    /// `what` of `id` is saved and can't be read (`why`, without its text), so it isn't shown.
    pub fn left_out(&self, what: Lost, id: &str, why: &str) {
        log_once(format!("{} {id} is left out: {why}", what.name()));
        lock(&self.missing).insert((what, id.to_string()));
    }

    /// What to tell the user of what's missing, if they haven't been told of it. A newer Trek's
    /// rows are another matter, which they hear of at launch.
    pub fn tell_unread(&self) -> Option<String> {
        if self.newer_schema.is_some() {
            return None;
        }
        let new: Vec<(Lost, String)> = {
            let missing = lock(&self.missing).clone();
            let mut told = lock(&self.told);
            let new = missing.difference(&told).cloned().collect();
            told.extend(missing);
            new
        };
        let key = |(what, id): &(Lost, String)| format!("unread:{}:{id}", what.name());
        let new: Vec<_> = (new.into_iter())
            .filter(|one| !self.done_once(&key(one)).unwrap_or(false))
            .collect();
        let noted: Result<()> = new.iter().try_for_each(|one| self.note_once(&key(one)));
        if let Err(e) = noted {
            tracing::warn!("note what the user was told of: {e:#}");
        }
        say(&new)
    }
}

fn say(missing: &[(Lost, String)]) -> Option<String> {
    let all: Vec<String> = [Lost::Thread, Lost::Project, Lost::Message, Lost::Comments]
        .into_iter()
        .map(|what| (what, missing.iter().filter(|(w, _)| *w == what).count()))
        .filter(|(_, n)| *n > 0)
        .map(|(what, n)| what.many(n))
        .collect();
    let (last, rest) = all.split_last()?;
    let list = match rest {
        [] => last.clone(),
        rest => format!("{} and {last}", rest.join(", ")),
    };
    Some(match missing.len() {
        1 => format!("Trek couldn't read {list}, so it isn't shown. It stays saved as it is."),
        _ => {
            format!("Trek couldn't read {list}, so they aren't shown. They stay saved as they are.")
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whats_missing_is_said_in_a_sentence() {
        let one = |what| (what, "x".to_string());
        assert_eq!(say(&[]), None);
        assert_eq!(
            say(&[one(Lost::Thread)]).unwrap(),
            "Trek couldn't read 1 saved thread, so it isn't shown. It stays saved as it is."
        );
        let all = [Lost::Message, Lost::Thread, Lost::Comments, Lost::Message];
        assert_eq!(
            say(&all.map(one)).unwrap(),
            "Trek couldn't read 1 saved thread, 2 saved messages and 1 saved set of review comments, so they aren't shown. They stay saved as they are."
        );
    }
}
