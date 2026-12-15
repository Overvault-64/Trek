//! A store in memory in place of this Mac's, for tests and the isolated app: nothing here
//! reaches a real calendar, contact, reminder or message.

use crate::{
    AccountKind, Answer, Calendar, Event, EventFields, Failure, Outcome, Part, Permission,
    Permissions, Person, Reminder, ReminderFields, Request, Text,
};

#[derive(Debug, Clone)]
pub struct Store {
    pub permissions: Permissions,
    /// What the owner would answer macOS's prompt.
    pub would_allow: bool,
    /// As a copy of Trek that isn't signed: the helper answers nothing.
    pub unsigned: bool,
    pub people: Vec<Person>,
    pub calendars: Vec<Calendar>,
    pub events: Vec<Event>,
    pub lists: Vec<Calendar>,
    pub reminders: Vec<Reminder>,
    /// Texts that would have gone.
    pub sent: Vec<Text>,
    /// Every request, in order.
    pub asked: Vec<Request>,
    /// How many it has made, for their ids.
    pub made: usize,
}

impl Default for Store {
    fn default() -> Self {
        Store {
            permissions: Permissions::all(Permission::Allowed),
            would_allow: true,
            unsigned: false,
            people: vec![],
            calendars: vec![],
            events: vec![],
            lists: vec![],
            reminders: vec![],
            sent: vec![],
            asked: vec![],
            made: 0,
        }
    }
}

/// A calendar of the store's.
pub fn calendar(id: &str, title: &str, account: &str, kind: AccountKind) -> Calendar {
    Calendar {
        id: id.into(),
        title: title.into(),
        account: account.into(),
        account_id: account.into(),
        kind,
        writable: !matches!(kind, AccountKind::Subscribed | AccountKind::Birthdays),
    }
}

impl Store {
    pub fn answer(&mut self, request: Request) -> Outcome {
        self.asked.push(request.clone());
        if self.unsigned {
            return Err(Failure::NotTrek);
        }
        if let Some(part) = request.part() {
            let now = self.permissions.of(part);
            if now != Permission::Allowed {
                return Err(Failure::Permission(part, now));
            }
        }
        match request {
            Request::Permissions => Ok(Answer::Permissions(self.permissions.clone())),
            Request::Ask { part } => {
                self.ask(part);
                Ok(Answer::Permissions(self.permissions.clone()))
            }
            Request::FindPeople { query } => {
                let q = query.to_lowercase();
                Ok(Answer::People(
                    self.people
                        .iter()
                        .filter(|p| p.name.to_lowercase().contains(&q) || has(p, &query))
                        .cloned()
                        .collect(),
                ))
            }
            Request::WhoHas { address } => Ok(Answer::People(
                self.people
                    .iter()
                    .filter(|p| has(p, &address))
                    .cloned()
                    .collect(),
            )),
            Request::Calendars => Ok(Answer::Calendars(self.calendars.clone())),
            Request::Events {
                calendars,
                from,
                to,
            } => {
                let mut found: Vec<Event> = self
                    .events
                    .iter()
                    .filter(|e| calendars.contains(&e.calendar_id) && e.start < to && e.end > from)
                    .cloned()
                    .collect();
                found.sort_by_key(|e| e.start);
                Ok(Answer::Events(found))
            }
            Request::Event { id, start } => self
                .events
                .iter()
                .find(|e| e.id == id && e.start == start)
                .map(|e| Answer::Events(vec![e.clone()]))
                .ok_or(Failure::NotFound),
            Request::AddEvent { calendar, set } => {
                let c = self
                    .calendars
                    .iter()
                    .find(|c| c.id == calendar && c.writable)
                    .ok_or(Failure::NotFound)?;
                self.made += 1;
                let mut e = Event {
                    id: format!("new-{}", self.made),
                    calendar_id: c.id.clone(),
                    calendar: c.title.clone(),
                    writable: true,
                    ..Event::default()
                };
                fill(&mut e, set);
                self.events.push(e.clone());
                Ok(Answer::Events(vec![e]))
            }
            Request::ChangeEvent { was, set } => {
                let e = self.events.iter_mut().find(|e| **e == *was);
                let e = e.ok_or(Failure::Changed)?;
                fill(e, set);
                Ok(Answer::Events(vec![e.clone()]))
            }
            Request::DeleteEvent { was } => {
                let at = self.events.iter().position(|e| *e == *was);
                self.events.remove(at.ok_or(Failure::Changed)?);
                Ok(Answer::Done)
            }
            Request::ReminderLists => Ok(Answer::Calendars(self.lists.clone())),
            Request::Reminders { lists, done } => Ok(Answer::Reminders(
                self.reminders
                    .iter()
                    .filter(|r| lists.is_empty() || lists.contains(&r.list_id))
                    .filter(|r| done || !r.done)
                    .cloned()
                    .collect(),
            )),
            Request::Reminder { id } => self
                .reminders
                .iter()
                .find(|r| r.id == id)
                .map(|r| Answer::Reminders(vec![r.clone()]))
                .ok_or(Failure::NotFound),
            Request::AddReminder { list, set } => {
                let l = self
                    .lists
                    .iter()
                    .find(|l| list.is_empty() || l.id == list)
                    .ok_or(Failure::NotFound)?;
                self.made += 1;
                let mut r = Reminder {
                    id: format!("new-{}", self.made),
                    list_id: l.id.clone(),
                    list: l.title.clone(),
                    ..Reminder::default()
                };
                fill_reminder(&mut r, set);
                self.reminders.push(r.clone());
                Ok(Answer::Reminders(vec![r]))
            }
            Request::ChangeReminder { was, set } => {
                let r = self.reminders.iter_mut().find(|r| **r == *was);
                let r = r.ok_or(Failure::Changed)?;
                fill_reminder(r, set);
                Ok(Answer::Reminders(vec![r.clone()]))
            }
            Request::SendText(text) => {
                self.sent.push(text);
                Ok(Answer::Done)
            }
        }
    }

    fn ask(&mut self, part: Part) {
        if self.permissions.of(part) == Permission::NotAsked {
            self.permissions.set(
                part,
                match self.would_allow {
                    true => Permission::Allowed,
                    false => Permission::Denied,
                },
            );
        }
    }
}

fn has(p: &Person, address: &str) -> bool {
    let want = crate::address(address);
    want.is_some()
        && p.phones
            .iter()
            .chain(&p.emails)
            .any(|(_, a)| crate::address(a) == want)
}

fn fill(e: &mut Event, set: EventFields) {
    let EventFields {
        title,
        start,
        end,
        all_day,
        location,
        notes,
    } = set;
    e.title = title.unwrap_or(std::mem::take(&mut e.title));
    e.start = start.unwrap_or(e.start);
    e.end = end.unwrap_or(e.end);
    e.all_day = all_day.unwrap_or(e.all_day);
    e.location = location.unwrap_or(std::mem::take(&mut e.location));
    e.notes = notes.unwrap_or(std::mem::take(&mut e.notes));
}

fn fill_reminder(r: &mut Reminder, set: ReminderFields) {
    let ReminderFields {
        title,
        notes,
        due,
        all_day,
        done,
    } = set;
    r.title = title.unwrap_or(std::mem::take(&mut r.title));
    r.notes = notes.unwrap_or(std::mem::take(&mut r.notes));
    r.due = due.or(r.due);
    r.all_day = all_day.unwrap_or(r.all_day);
    r.done = done.unwrap_or(r.done);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_changed_since_the_owner_was_asked_isnt_touched() {
        let mut s = Store {
            calendars: vec![calendar("c", "Home", "iCloud", AccountKind::CalDav)],
            ..Store::default()
        };
        let set = EventFields {
            title: Some("Dinner".into()),
            start: Some(100),
            end: Some(200),
            ..Default::default()
        };
        let Ok(Answer::Events(made)) = s.answer(Request::AddEvent {
            calendar: "c".into(),
            set,
        }) else {
            panic!("it's added");
        };
        let was = Box::new(made[0].clone());
        s.events[0].location = "Elsewhere".into();
        assert_eq!(
            s.answer(Request::DeleteEvent { was }),
            Err(Failure::Changed)
        );
        assert_eq!(s.events.len(), 1);
    }

    #[test]
    fn nothing_is_read_or_sent_without_the_permission() {
        let mut s = Store {
            permissions: Permissions::all(Permission::Denied),
            ..Store::default()
        };
        let text = Text {
            to: "+15550101234".into(),
            text: "hi".into(),
            sms: false,
        };
        assert_eq!(
            s.answer(Request::SendText(text)),
            Err(Failure::Permission(Part::Messages, Permission::Denied))
        );
        assert!(s.sent.is_empty());
    }
}
