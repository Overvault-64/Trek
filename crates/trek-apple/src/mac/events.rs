//! Apple's Calendar and Reminders, through EventKit.

use super::{date, ns, seconds, status, words};
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{Bool, NSObjectProtocol};
use objc2::sel;
use objc2_event_kit::{
    EKCalendar, EKEntityType, EKEvent, EKEventStore, EKParticipant, EKParticipantStatus,
    EKReminder, EKSourceType, EKSpan,
};
use objc2_foundation::{
    NSArray, NSCalendar, NSCalendarUnit, NSDateComponentUndefined, NSDateComponents, NSError,
};
use std::sync::mpsc;
use std::time::Duration;
use trek_apple::{
    AccountKind, Answer, Calendar, Event, EventFields, Failure, Guest, MOST, Outcome, Permission,
    Reminder, ReminderFields, Request,
};

fn entity(reminders: bool) -> EKEntityType {
    match reminders {
        true => EKEntityType::Reminder,
        false => EKEntityType::Event,
    }
}

pub fn permission(reminders: bool) -> Permission {
    // SAFETY: reads the status; asks nothing.
    status(unsafe { EKEventStore::authorizationStatusForEntityType(entity(reminders)) }.0)
}

pub fn ask(reminders: bool, most: Duration) {
    let (tx, rx) = mpsc::channel();
    let said = RcBlock::new(move |_: Bool, _: *mut NSError| {
        let _ = tx.send(());
    });
    // SAFETY: the store and the block are kept until the answer comes.
    unsafe {
        let store = EKEventStore::new();
        let said = RcBlock::as_ptr(&said);
        // macOS 14 split reading from adding; before it there's one question for both.
        if store.respondsToSelector(sel!(requestFullAccessToEventsWithCompletion:)) {
            match reminders {
                true => store.requestFullAccessToRemindersWithCompletion(said),
                false => store.requestFullAccessToEventsWithCompletion(said),
            }
        } else {
            #[allow(deprecated)]
            store.requestAccessToEntityType_completion(entity(reminders), said);
        }
        let _ = rx.recv_timeout(most);
    }
}

pub fn answer(request: Request) -> Outcome {
    // SAFETY: a plain object, used on this thread.
    let store = unsafe { EKEventStore::new() };
    match request {
        Request::Calendars => Ok(Answer::Calendars(calendars(&store, false))),
        Request::ReminderLists => Ok(Answer::Calendars(calendars(&store, true))),
        Request::Events {
            calendars,
            from,
            to,
        } => Ok(Answer::Events(events(&store, &calendars, from, to))),
        Request::Event { id, start } => {
            let found = one(&store, &id, start).ok_or(Failure::NotFound)?;
            Ok(Answer::Events(vec![event(&found)]))
        }
        Request::AddEvent { calendar, set } => {
            // SAFETY: objects of this store's, on this thread.
            unsafe {
                let into = store
                    .calendarWithIdentifier(&ns(&calendar))
                    .filter(|c| c.allowsContentModifications())
                    .ok_or(Failure::NotFound)?;
                let new = EKEvent::eventWithEventStore(&store);
                new.setCalendar(Some(&into));
                fill(&new, &set);
                store
                    .saveEvent_span_commit_error(&new, EKSpan::ThisEvent, true)
                    .map_err(said)?;
                Ok(Answer::Events(vec![event(&new)]))
            }
        }
        Request::ChangeEvent { was, set } => {
            let found = still(&store, &was)?;
            fill(&found, &set);
            // SAFETY: as above.
            unsafe { store.saveEvent_span_commit_error(&found, EKSpan::ThisEvent, true) }
                .map_err(said)?;
            Ok(Answer::Events(vec![event(&found)]))
        }
        Request::DeleteEvent { was } => {
            let found = still(&store, &was)?;
            // SAFETY: as above.
            unsafe { store.removeEvent_span_commit_error(&found, EKSpan::ThisEvent, true) }
                .map_err(said)?;
            Ok(Answer::Done)
        }
        Request::Reminders { lists, done } => reminders(&store, &lists, done),
        Request::Reminder { id } => {
            let found = a_reminder(&store, &id)?;
            Ok(Answer::Reminders(vec![reminder(&found)]))
        }
        Request::AddReminder { list, set } => {
            // SAFETY: as above.
            unsafe {
                let into = match list.is_empty() {
                    true => store.defaultCalendarForNewReminders(),
                    false => store.calendarWithIdentifier(&ns(&list)),
                }
                .filter(|c| c.allowsContentModifications())
                .ok_or(Failure::NotFound)?;
                let new = EKReminder::reminderWithEventStore(&store);
                new.setCalendar(Some(&into));
                fill_reminder(&new, &set);
                store.saveReminder_commit_error(&new, true).map_err(said)?;
                Ok(Answer::Reminders(vec![reminder(&new)]))
            }
        }
        Request::ChangeReminder { was, set } => {
            let found = a_reminder(&store, &was.id)?;
            if reminder(&found) != *was {
                return Err(Failure::Changed);
            }
            fill_reminder(&found, &set);
            // SAFETY: as above.
            unsafe { store.saveReminder_commit_error(&found, true) }.map_err(said)?;
            Ok(Answer::Reminders(vec![reminder(&found)]))
        }
        _ => Err(Failure::Other("That isn't for the calendar.".into())),
    }
}

fn said(e: Retained<NSError>) -> Failure {
    Failure::Other(e.localizedDescription().to_string())
}

fn calendars(store: &EKEventStore, reminders: bool) -> Vec<Calendar> {
    // SAFETY: reads objects of this store's.
    unsafe {
        store
            .calendarsForEntityType(entity(reminders))
            .iter()
            .map(|c| calendar(&c))
            .collect()
    }
}

fn calendar(c: &EKCalendar) -> Calendar {
    // SAFETY: reads properties.
    unsafe {
        let source = c.source();
        Calendar {
            id: c.calendarIdentifier().to_string(),
            title: c.title().to_string(),
            account: source
                .as_ref()
                .map(|s| s.title().to_string())
                .unwrap_or_default(),
            account_id: source
                .as_ref()
                .map(|s| s.sourceIdentifier().to_string())
                .unwrap_or_default(),
            kind: match source.map(|s| s.sourceType()) {
                Some(EKSourceType::Exchange) => AccountKind::Exchange,
                Some(EKSourceType::CalDAV | EKSourceType::MobileMe) => AccountKind::CalDav,
                Some(EKSourceType::Subscribed) => AccountKind::Subscribed,
                Some(EKSourceType::Birthdays) => AccountKind::Birthdays,
                _ => AccountKind::Local,
            },
            writable: c.allowsContentModifications(),
        }
    }
}

/// The calendars with ids `ids` that are there.
fn named(store: &EKEventStore, ids: &[String]) -> Retained<NSArray<EKCalendar>> {
    let found: Vec<Retained<EKCalendar>> = ids
        .iter()
        // SAFETY: reads this store.
        .filter_map(|id| unsafe { store.calendarWithIdentifier(&ns(id)) })
        .collect();
    NSArray::from_retained_slice(&found)
}

fn events(store: &EKEventStore, calendars: &[String], from: i64, to: i64) -> Vec<Event> {
    let within = named(store, calendars);
    // None named means none wanted: EventKit would take it as every calendar.
    if within.is_empty() {
        return vec![];
    }
    // SAFETY: live objects of this store's.
    let mut found: Vec<Event> = unsafe {
        let p = store.predicateForEventsWithStartDate_endDate_calendars(
            &date(from),
            &date(to),
            Some(&within),
        );
        store
            .eventsMatchingPredicate(&p)
            .iter()
            .map(|e| event(&e))
            .collect()
    };
    found.sort_by_key(|e| e.start);
    found.truncate(MOST);
    found
}

/// The event `id`, at the time of it that starts at `start` when it repeats.
fn one(store: &EKEventStore, id: &str, start: i64) -> Option<Retained<EKEvent>> {
    // SAFETY: reads this store.
    unsafe {
        let first = store.eventWithIdentifier(&ns(id))?;
        if seconds(&first.startDate()) == start {
            return Some(first);
        }
        let within = NSArray::from_retained_slice(&[first.calendar()?]);
        let p = store.predicateForEventsWithStartDate_endDate_calendars(
            &date(start - 1),
            &date(start + 1),
            Some(&within),
        );
        store.eventsMatchingPredicate(&p).iter().find(|e| {
            seconds(&e.startDate()) == start
                && e.eventIdentifier().is_some_and(|i| i.to_string() == id)
        })
    }
}

/// The event `was`, if it's still what it was then.
fn still(store: &EKEventStore, was: &Event) -> Result<Retained<EKEvent>, Failure> {
    let found = one(store, &was.id, was.start).ok_or(Failure::Changed)?;
    match event(&found) == *was {
        true => Ok(found),
        false => Err(Failure::Changed),
    }
}

fn event(e: &EKEvent) -> Event {
    // SAFETY: reads properties.
    unsafe {
        let c = e.calendar();
        Event {
            id: words(e.eventIdentifier()),
            calendar_id: c
                .as_ref()
                .map(|c| c.calendarIdentifier().to_string())
                .unwrap_or_default(),
            calendar: c
                .as_ref()
                .map(|c| c.title().to_string())
                .unwrap_or_default(),
            title: e.title().to_string(),
            start: seconds(&e.startDate()),
            end: seconds(&e.endDate()),
            all_day: e.isAllDay(),
            location: words(e.location()),
            notes: words(e.notes()),
            url: e
                .URL()
                .and_then(|u| u.absoluteString())
                .map(|u| u.to_string())
                .unwrap_or_default(),
            guests: e
                .attendees()
                .map(|a| a.iter().map(|g| guest(&g)).collect())
                .unwrap_or_default(),
            repeats: e.hasRecurrenceRules() || e.isDetached(),
            writable: c.is_some_and(|c| c.allowsContentModifications()),
        }
    }
}

fn guest(g: &EKParticipant) -> Guest {
    // SAFETY: reads properties.
    unsafe {
        let url = words(g.URL().absoluteString());
        Guest {
            name: words(g.name()),
            email: url.strip_prefix("mailto:").unwrap_or_default().to_string(),
            answer: match g.participantStatus() {
                EKParticipantStatus::Accepted => "accepted",
                EKParticipantStatus::Declined => "declined",
                EKParticipantStatus::Tentative => "maybe",
                _ => "no answer",
            }
            .into(),
            me: g.isCurrentUser(),
        }
    }
}

fn fill(e: &EKEvent, set: &EventFields) {
    // SAFETY: sets properties on an object of this thread's.
    unsafe {
        if let Some(t) = &set.title {
            e.setTitle(Some(&ns(t)));
        }
        if let Some(all) = set.all_day {
            e.setAllDay(all);
        }
        if let Some(at) = set.start {
            e.setStartDate(Some(&date(at)));
        }
        if let Some(at) = set.end {
            e.setEndDate(Some(&date(at)));
        }
        if let Some(l) = &set.location {
            e.setLocation(Some(&ns(l)));
        }
        if let Some(n) = &set.notes {
            e.setNotes(Some(&ns(n)));
        }
    }
}

fn reminders(store: &EKEventStore, lists: &[String], done: bool) -> Outcome {
    let within = named(store, lists);
    if !lists.is_empty() && within.is_empty() {
        return Err(Failure::NotFound);
    }
    let (tx, rx) = mpsc::channel();
    // SAFETY: the block is kept until it has run; what it's handed is read inside it.
    unsafe {
        let within = (!within.is_empty()).then_some(&*within);
        let p = match done {
            true => store.predicateForRemindersInCalendars(within),
            false => store.predicateForIncompleteRemindersWithDueDateStarting_ending_calendars(
                None, None, within,
            ),
        };
        let block = RcBlock::new(move |found: *mut NSArray<EKReminder>| {
            let found: Vec<Reminder> = found
                .as_ref()
                .map(|f| f.iter().map(|r| reminder(&r)).collect())
                .unwrap_or_default();
            let _ = tx.send(found);
        });
        let _fetch = store.fetchRemindersMatchingPredicate_completion(&p, &block);
        let mut found = rx
            .recv_timeout(Duration::from_secs(30))
            .map_err(|_| Failure::Other("Reminders didn't answer.".into()))?;
        found.sort_by_key(|r| (r.done, r.due.is_none(), r.due));
        found.truncate(MOST);
        Ok(Answer::Reminders(found))
    }
}

fn a_reminder(store: &EKEventStore, id: &str) -> Result<Retained<EKReminder>, Failure> {
    // SAFETY: reads this store.
    unsafe { store.calendarItemWithIdentifier(&ns(id)) }
        .and_then(|i| i.downcast::<EKReminder>().ok())
        .ok_or(Failure::NotFound)
}

fn reminder(r: &EKReminder) -> Reminder {
    // SAFETY: reads properties.
    unsafe {
        let c = r.calendar();
        let due = r.dueDateComponents();
        Reminder {
            id: r.calendarItemIdentifier().to_string(),
            list_id: c
                .as_ref()
                .map(|c| c.calendarIdentifier().to_string())
                .unwrap_or_default(),
            list: c.map(|c| c.title().to_string()).unwrap_or_default(),
            title: r.title().to_string(),
            notes: words(r.notes()),
            due: due
                .as_ref()
                .and_then(|d| NSCalendar::currentCalendar().dateFromComponents(d))
                .map(|d| seconds(&d)),
            all_day: due.is_some_and(|d| d.hour() == NSDateComponentUndefined),
            done: r.isCompleted(),
        }
    }
}

fn fill_reminder(r: &EKReminder, set: &ReminderFields) {
    // SAFETY: sets properties on an object of this thread's.
    unsafe {
        if let Some(t) = &set.title {
            r.setTitle(Some(&ns(t)));
        }
        if let Some(n) = &set.notes {
            r.setNotes(Some(&ns(n)));
        }
        if let Some(at) = set.due {
            let day = NSCalendarUnit::Year | NSCalendarUnit::Month | NSCalendarUnit::Day;
            let units = match set.all_day {
                Some(true) => day,
                _ => day | NSCalendarUnit::Hour | NSCalendarUnit::Minute,
            };
            let due: Retained<NSDateComponents> =
                NSCalendar::currentCalendar().components_fromDate(units, &date(at));
            r.setDueDateComponents(Some(&due));
        }
        if let Some(done) = set.done {
            r.setCompleted(done);
        }
    }
}
