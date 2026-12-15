//! Calendar files (iCalendar, RFC 5545) as schools' systems publish them: events and to-dos,
//! the ones that repeat spelled out within the days asked about. What isn't understood is left
//! out rather than guessed at, and nothing in a file can make reading it run long.

use chrono::{
    DateTime, Datelike, Duration, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Utc,
    Weekday,
};
use chrono_tz::Tz;
use std::collections::{HashMap, HashSet};

/// The most events one file is read for, and the most one look gives.
const MOST_EVENTS: usize = 5000;
const MOST_FOUND: usize = 2000;
/// The most steps one repeating event is followed for, and the most work all of a file's take.
const MOST_STEPS: usize = 20_000;
const MOST_WORK: usize = 1_000_000;
/// The most a rule's lists hold (every weekday of a month by its place is 35).
const MOST_LISTED: usize = 64;
/// The most dates an event leaves out, and the most it adds to its rule's.
const MOST_WITHOUT: usize = 2000;
const MOST_ALSO: usize = 500;
/// The longest a name, a place or an address is kept, and an event's notes: every time of an event
/// that repeats has its own copy.
const LONGEST_LINE: usize = 500;
const LONGEST_URL: usize = 2000;
const LONGEST_NOTES: usize = 4000;
/// The longest a property's name with its parameters is.
const LONGEST_HEAD: usize = 4000;
/// The longest an event lasts, in seconds.
const LONGEST: i64 = 10 * 366 * 86_400;
/// The years a time may be in. Reckoning with one further off can run off the end of the calendar.
const YEARS: std::ops::RangeInclusive<i32> = 1900..=2200;

/// One event or to-do, at one time.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub uid: String,
    pub title: String,
    /// Seconds since 1970; for a to-do, when it's due.
    pub start: i64,
    pub end: i64,
    pub all_day: bool,
    pub location: String,
    pub notes: String,
    pub url: String,
    pub todo: bool,
}

/// A time in a file: in a zone, in UTC, or wherever the reader is.
#[derive(Debug, Clone, Copy, PartialEq)]
struct At {
    naive: NaiveDateTime,
    zone: Zone,
    day: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Zone {
    Here,
    Named(Tz),
}

impl At {
    fn seconds(&self) -> Option<i64> {
        self.with(self.naive)
    }

    /// `naive` in this one's zone. A time the clocks skip is the one an hour on.
    fn with(&self, naive: NaiveDateTime) -> Option<i64> {
        fn of<T: TimeZone>(zone: &T, t: NaiveDateTime) -> Option<i64> {
            zone.from_local_datetime(&t)
                .earliest()
                .or_else(|| {
                    zone.from_local_datetime(&t.checked_add_signed(Duration::hours(1))?)
                        .earliest()
                })
                .map(|t| t.timestamp())
        }
        match self.zone {
            Zone::Here => of(&Local, naive),
            Zone::Named(tz) => of(&tz, naive),
        }
    }
}

#[derive(Debug, Default)]
struct Raw {
    uid: String,
    title: String,
    location: String,
    notes: String,
    url: String,
    start: Option<At>,
    end: Option<At>,
    due: Option<At>,
    length: Option<i64>,
    rule: Option<String>,
    without: Vec<At>,
    also: Vec<At>,
    /// The time of the repeating event this one stands in for.
    instead_of: Option<At>,
    cancelled: bool,
    done: bool,
    todo: bool,
}

/// Whether `text` is a calendar file at all.
pub fn is_calendar(text: &str) -> bool {
    text.trim_start_matches('\u{feff}')
        .trim_start()
        .get(..15)
        .is_some_and(|s| s.eq_ignore_ascii_case("BEGIN:VCALENDAR"))
}

/// Everything in `text` that touches the time from `from` to `to`, the soonest first.
pub fn entries(text: &str, from: i64, to: i64) -> Vec<Entry> {
    let raws = read(text);
    // Times changed on their own, by the event they're of: the rule doesn't give those.
    let mut replaced: HashMap<&str, HashSet<i64>> = HashMap::new();
    for r in &raws {
        if let Some(at) = r.instead_of.and_then(|a| a.seconds()) {
            replaced.entry(&r.uid).or_default().insert(at);
        }
    }
    let mut out = vec![];
    let mut work = MOST_WORK;
    for r in &raws {
        if out.len() >= MOST_FOUND {
            break;
        }
        if r.cancelled || r.done {
            continue;
        }
        let Some(first) = (if r.todo { r.due.or(r.start) } else { r.start }) else {
            continue;
        };
        let Some(start) = first.seconds() else {
            continue;
        };
        let length = match (r.todo, r.end.and_then(|e| e.seconds()), r.length) {
            (true, ..) => 0,
            (_, Some(end), _) => (end - start).max(0),
            (_, None, Some(l)) => l,
            (_, None, None) if first.day => 86_400,
            _ => 0,
        }
        .min(LONGEST);
        let none = HashSet::new();
        let gone = replaced.get(r.uid.as_str()).unwrap_or(&none);
        let times = match (&r.rule, r.instead_of) {
            (Some(rule), None) => {
                let within = (from.saturating_sub(length), to);
                repeats(&first, rule, &r.without, gone, within, &mut work)
            }
            _ => vec![start],
        };
        let also = r.also.iter().filter_map(|a| a.seconds());
        let mut had = HashSet::new();
        for start in times.into_iter().chain(also) {
            if !had.insert(start) {
                continue;
            }
            let end = start + length;
            if start >= to || end < from || (end == from && length > 0) {
                continue;
            }
            out.push(Entry {
                uid: r.uid.clone(),
                title: r.title.clone(),
                start,
                // A whole day's end is its last second, not the next day's first.
                end: if first.day && length > 0 {
                    end - 1
                } else {
                    end
                },
                all_day: first.day,
                location: r.location.clone(),
                notes: r.notes.clone(),
                url: r.url.clone(),
                todo: r.todo,
            });
            if out.len() >= MOST_FOUND {
                break;
            }
        }
    }
    out.sort_by(|a, b| (a.start, &a.title).cmp(&(b.start, &b.title)));
    out
}

/// The lines of a file with the long ones, broken over several, put back together.
fn unfold(text: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for line in text.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        match (line.strip_prefix([' ', '\t']), out.last_mut()) {
            (Some(rest), Some(last)) => last.push_str(rest),
            _ => out.push(line.to_string()),
        }
    }
    out
}

/// `NAME;PARAM=value;PARAM="a:b":the value`.
fn property(line: &str) -> Option<(String, Vec<(String, String)>, &str)> {
    let mut quoted = false;
    let colon = line.char_indices().find(|(_, c)| {
        if *c == '"' {
            quoted = !quoted;
        }
        *c == ':' && !quoted
    })?;
    let (head, value) = (&line[..colon.0], &line[colon.0 + 1..]);
    if head.len() > LONGEST_HEAD {
        return None;
    }
    let mut parts = vec![];
    let (mut cur, mut quoted) = (String::new(), false);
    for c in head.chars() {
        match c {
            '"' => quoted = !quoted,
            ';' if !quoted => parts.push(std::mem::take(&mut cur)),
            c => cur.push(c),
        }
    }
    parts.push(cur);
    let mut parts = parts.into_iter();
    let name = parts.next()?.trim().to_ascii_uppercase();
    let params = parts
        .filter_map(|p| {
            p.split_once('=')
                .map(|(k, v)| (k.trim().to_ascii_uppercase(), v.trim().to_string()))
        })
        .collect();
    Some((name, params, value))
}

/// `text` up to its `most`th character.
fn cut(text: &str, most: usize) -> &str {
    text.char_indices()
        .nth(most)
        .map_or(text, |(at, _)| &text[..at])
}

fn unescape(text: &str, most: usize) -> String {
    let text = cut(text, most);
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('n' | 'N') => out.push('\n'),
                Some(c) => out.push(c),
                None => {}
            },
            c => out.push(c),
        }
    }
    out.trim().to_string()
}

fn read(text: &str) -> Vec<Raw> {
    let mut out = vec![];
    let mut cur: Option<Raw> = None;
    // What's inside an event and isn't it (an alarm).
    let mut inner = 0usize;
    for line in unfold(text.trim_start_matches('\u{feff}')) {
        let Some((name, params, value)) = property(&line) else {
            continue;
        };
        let what = value.trim().to_ascii_uppercase();
        match name.as_str() {
            "BEGIN" if cur.is_some() => {
                inner += 1;
                continue;
            }
            "BEGIN" if what == "VEVENT" || what == "VTODO" => {
                cur = Some(Raw {
                    todo: what == "VTODO",
                    ..Raw::default()
                });
                continue;
            }
            "END" if inner > 0 => {
                inner -= 1;
                continue;
            }
            "END" if what == "VEVENT" || what == "VTODO" => {
                out.extend(cur.take());
                if out.len() >= MOST_EVENTS {
                    break;
                }
                continue;
            }
            _ => {}
        }
        let Some(r) = cur.as_mut().filter(|_| inner == 0) else {
            continue;
        };
        // Once for the line, which can hold any number of dates.
        let zone = (params.iter())
            .find(|(k, _)| k == "TZID")
            .map_or(Zone::Here, |(_, id)| zone(id));
        let at = |v: &str| time(v, zone);
        match name.as_str() {
            "UID" => r.uid = cut(value.trim(), LONGEST_LINE).to_string(),
            "SUMMARY" => r.title = unescape(value, LONGEST_LINE),
            "LOCATION" => r.location = unescape(value, LONGEST_LINE),
            "DESCRIPTION" => r.notes = unescape(value, LONGEST_NOTES),
            "URL" => r.url = cut(value.trim(), LONGEST_URL).to_string(),
            "DTSTART" => r.start = at(value),
            "DTEND" => r.end = at(value),
            "DUE" => r.due = at(value),
            "DURATION" => r.length = duration(value.trim()),
            "RRULE" => r.rule = Some(value.trim().to_string()),
            "EXDATE" => {
                let room = MOST_WITHOUT - r.without.len();
                r.without.extend(value.split(',').take(room).filter_map(at));
            }
            "RDATE" => {
                let room = MOST_ALSO - r.also.len();
                r.also.extend(value.split(',').take(room).filter_map(at));
            }
            "RECURRENCE-ID" => r.instead_of = at(value),
            "STATUS" => {
                r.cancelled = what == "CANCELLED";
                r.done = what == "COMPLETED";
            }
            _ => {}
        }
    }
    out
}

/// `20261218T150000Z`, `20261218T150000` in `zone`, or `20261218`.
fn time(value: &str, zone: Zone) -> Option<At> {
    let v = value.trim();
    if let Ok(day) = NaiveDate::parse_from_str(v, "%Y%m%d") {
        if !YEARS.contains(&day.year()) {
            return None;
        }
        return Some(At {
            naive: day.and_time(NaiveTime::MIN),
            zone: Zone::Here,
            day: true,
        });
    }
    let (v, utc) = match v.strip_suffix(['Z', 'z']) {
        Some(v) => (v, true),
        None => (v, false),
    };
    let naive = NaiveDateTime::parse_from_str(v, "%Y%m%dT%H%M%S")
        .ok()
        .filter(|t| YEARS.contains(&t.year()))?;
    let zone = match utc {
        true => Zone::Named(Tz::UTC),
        false => zone,
    };
    Some(At {
        naive,
        zone,
        day: false,
    })
}

/// A zone by its name: the usual ones, and what Outlook calls them. One that isn't known is
/// taken as this computer's.
fn zone(id: &str) -> Zone {
    let id = id.trim().trim_matches('"');
    let id = match id {
        "Eastern Standard Time" => "America/New_York",
        "Central Standard Time" => "America/Chicago",
        "Mountain Standard Time" => "America/Denver",
        "US Mountain Standard Time" => "America/Phoenix",
        "Pacific Standard Time" => "America/Los_Angeles",
        "Alaskan Standard Time" => "America/Anchorage",
        "Hawaiian Standard Time" => "Pacific/Honolulu",
        "Atlantic Standard Time" => "America/Halifax",
        "GMT Standard Time" => "Europe/London",
        "W. Europe Standard Time" => "Europe/Berlin",
        "Romance Standard Time" => "Europe/Paris",
        "Central Europe Standard Time" => "Europe/Budapest",
        "Central European Standard Time" => "Europe/Warsaw",
        "E. Europe Standard Time" | "GTB Standard Time" => "Europe/Bucharest",
        "FLE Standard Time" => "Europe/Helsinki",
        "India Standard Time" => "Asia/Kolkata",
        "China Standard Time" => "Asia/Shanghai",
        "Singapore Standard Time" => "Asia/Singapore",
        "Tokyo Standard Time" => "Asia/Tokyo",
        "Korea Standard Time" => "Asia/Seoul",
        "AUS Eastern Standard Time" => "Australia/Sydney",
        "New Zealand Standard Time" => "Pacific/Auckland",
        // "/freeassociation.sourceforge.net/America/New_York" and its like.
        id => {
            let parts: Vec<&str> = id.split('/').collect();
            return (parts.len().saturating_sub(3)..parts.len())
                .find_map(|from| parts[from..].join("/").parse::<Tz>().ok())
                .map_or(Zone::Here, Zone::Named);
        }
    };
    id.parse::<Tz>().map_or(Zone::Here, Zone::Named)
}

/// `PT1H30M`, `P1D`, `P2W` in seconds.
fn duration(value: &str) -> Option<i64> {
    let v = value.strip_prefix('+').unwrap_or(value).strip_prefix('P')?;
    let (mut total, mut n) = (0i64, 0i64);
    for c in v.chars() {
        let unit = match c {
            '0'..='9' => {
                n = n.checked_mul(10)?.checked_add(c.to_digit(10)?.into())?;
                continue;
            }
            'T' => continue,
            'W' => 7 * 86_400,
            'D' => 86_400,
            'H' => 3600,
            'M' => 60,
            'S' => 1,
            _ => return None,
        };
        total = total.checked_add(n.checked_mul(unit)?)?;
        n = 0;
    }
    Some(total)
}

struct Rule {
    every: i64,
    count: Option<usize>,
    until: Option<i64>,
    /// Which weekday, and which of them in the month (the second, the last) if it says.
    days: Vec<(i64, Weekday)>,
    month_days: Vec<i64>,
    months: Vec<u32>,
}

fn weekday(code: &str) -> Option<Weekday> {
    Some(match code {
        "MO" => Weekday::Mon,
        "TU" => Weekday::Tue,
        "WE" => Weekday::Wed,
        "TH" => Weekday::Thu,
        "FR" => Weekday::Fri,
        "SA" => Weekday::Sat,
        "SU" => Weekday::Sun,
        _ => return None,
    })
}

/// The times `rule` gives an event that first happens at `first`, between `from` and `to`. A
/// rule with a part that isn't known gives the first time alone.
fn repeats(
    first: &At,
    rule: &str,
    without: &[At],
    replaced: &HashSet<i64>,
    (from, to): (i64, i64),
    work: &mut usize,
) -> Vec<i64> {
    let Some(start) = first.seconds() else {
        return vec![];
    };
    let mut freq = String::new();
    let mut r = Rule {
        every: 1,
        count: None,
        until: None,
        days: vec![],
        month_days: vec![],
        months: vec![],
    };
    for part in rule.split(';').filter(|p| !p.is_empty()) {
        let Some((k, v)) = part.split_once('=') else {
            return vec![start];
        };
        let ok = match k.to_ascii_uppercase().as_str() {
            "FREQ" => {
                freq = v.to_ascii_uppercase();
                true
            }
            "INTERVAL" => v
                .parse()
                .ok()
                .filter(|n| (1..=1000).contains(n))
                .map(|n| r.every = n)
                .is_some(),
            "COUNT" => v.parse().map(|n| r.count = Some(n)).is_ok(),
            "UNTIL" => time(v, Zone::Here)
                .and_then(|t| match (t.day, t.zone) {
                    // A day: all of it.
                    (true, _) => first.with(t.naive + Duration::days(1)).map(|t| t - 1),
                    (false, Zone::Here) => first.with(t.naive),
                    _ => t.seconds(),
                })
                .map(|t| r.until = Some(t))
                .is_some(),
            "BYDAY" => v.split(',').all(|d| {
                let d = d.trim();
                let Some(at) = d.len().checked_sub(2).filter(|at| d.is_char_boundary(*at)) else {
                    return false;
                };
                let nth = match &d[..at] {
                    "" => Some(0),
                    n => n.parse::<i64>().ok().filter(|n| (-5..=5).contains(n)),
                };
                match (nth, weekday(&d[at..].to_ascii_uppercase())) {
                    (Some(n), Some(day)) => {
                        r.days.push((n, day));
                        true
                    }
                    _ => false,
                }
            }),
            "BYMONTHDAY" => v.split(',').all(|d| {
                d.trim()
                    .parse()
                    .ok()
                    .filter(|n: &i64| (1..=31).contains(&n.abs()))
                    .map(|n| r.month_days.push(n))
                    .is_some()
            }),
            "BYMONTH" => v.split(',').all(|m| {
                m.trim()
                    .parse()
                    .ok()
                    .filter(|n| (1..=12).contains(n))
                    .map(|n| r.months.push(n))
                    .is_some()
            }),
            "WKST" => true,
            _ => false,
        };
        let long = r.days.len().max(r.month_days.len()).max(r.months.len()) > MOST_LISTED;
        if !ok || long {
            return vec![start];
        }
    }
    r.months.sort_unstable();
    r.months.dedup();
    // What one time round costs.
    let each = (1 + r.days.len() + r.month_days.len()) * r.months.len().max(1);
    let day0 = first.naive.date();
    let at_time = first.naive.time();
    let excluded: HashSet<i64> = without
        .iter()
        .filter_map(|w| match w.day && !first.day {
            // A day left out of an event with a time: that day's.
            true => first.with(w.naive.date().and_time(at_time)),
            false => w.seconds(),
        })
        .collect();
    let mut out = vec![];
    let mut given = 0usize;
    for step in 0..MOST_STEPS as i64 {
        *work = work.saturating_sub(each);
        if *work == 0 {
            break;
        }
        let Some(mut days) = period(&freq, &r, day0, step) else {
            break;
        };
        days.retain(|d| *d >= day0 && (r.months.is_empty() || r.months.contains(&d.month())));
        days.sort();
        days.dedup();
        for d in days {
            let Some(t) = first.with(d.and_time(at_time)) else {
                continue;
            };
            if r.until.is_some_and(|u| t > u) || r.count.is_some_and(|c| given >= c) || t >= to {
                return out;
            }
            given += 1;
            if t >= from && !excluded.contains(&t) && !replaced.contains(&t) {
                out.push(t);
            }
        }
    }
    out
}

/// The days the `step`th time round has. `None`: the rule isn't one that's known, or it has run
/// off the calendar.
fn period(freq: &str, r: &Rule, day0: NaiveDate, step: i64) -> Option<Vec<NaiveDate>> {
    let n = step.checked_mul(r.every)?;
    let near = |d: NaiveDate| YEARS.contains(&d.year()).then_some(d);
    let listed = |d: &NaiveDate| r.days.is_empty() || r.days.iter().any(|(_, w)| *w == d.weekday());
    Some(match freq {
        "DAILY" => {
            let d = near(day0.checked_add_signed(Duration::try_days(n)?)?)?;
            match listed(&d) {
                true => vec![d],
                false => vec![],
            }
        }
        "WEEKLY" => {
            let into_week = Duration::days(day0.weekday().num_days_from_monday().into());
            let that_week = near(day0.checked_add_signed(Duration::try_weeks(n)?)?)?;
            let monday = that_week.checked_sub_signed(into_week)?;
            match r.days.is_empty() {
                true => vec![that_week],
                false => (0..7)
                    .filter_map(|i| monday.checked_add_signed(Duration::days(i)))
                    .filter(listed)
                    .collect(),
            }
        }
        "MONTHLY" => {
            let months = i64::from(day0.year()) * 12 + i64::from(day0.month0()) + n;
            in_month(
                r,
                day0,
                i32::try_from(months / 12).ok()?,
                (months % 12) as u32 + 1,
            )?
        }
        "YEARLY" => {
            let year = i32::try_from(i64::from(day0.year()) + n).ok()?;
            let months = match r.months.is_empty() {
                true => vec![day0.month()],
                false => r.months.clone(),
            };
            let mut out = vec![];
            for m in months {
                out.extend(in_month(r, day0, year, m)?);
            }
            out
        }
        _ => return None,
    })
}

fn in_month(r: &Rule, day0: NaiveDate, year: i32, month: u32) -> Option<Vec<NaiveDate>> {
    let first = NaiveDate::from_ymd_opt(year, month, 1).filter(|d| YEARS.contains(&d.year()))?;
    let all: Vec<NaiveDate> = first
        .iter_days()
        .take_while(|d| d.month() == month)
        .collect();
    let len = all.len() as i64;
    if !r.month_days.is_empty() {
        return Some(
            r.month_days
                .iter()
                .map(|n| if *n < 0 { len + n } else { n - 1 })
                .filter_map(|i| all.get(usize::try_from(i).ok()?).copied())
                .filter(|d| r.days.is_empty() || r.days.iter().any(|(_, w)| *w == d.weekday()))
                .collect(),
        );
    }
    if r.days.is_empty() {
        return Some(all.get(day0.day0() as usize).copied().into_iter().collect());
    }
    let mut out = vec![];
    for (nth, w) in &r.days {
        let those: Vec<NaiveDate> = all.iter().filter(|d| d.weekday() == *w).copied().collect();
        match nth {
            0 => out.extend(those),
            n if *n > 0 => out.extend(those.get(*n as usize - 1)),
            n => out.extend(
                those
                    .len()
                    .checked_sub(n.unsigned_abs() as usize)
                    .map(|i| those[i]),
            ),
        }
    }
    Some(out)
}

/// `at` in UTC as a file has it, for tests and the stand-in feed.
pub fn stamp(at: i64) -> String {
    DateTime::<Utc>::from_timestamp(at, 0)
        .unwrap_or_default()
        .format("%Y%m%dT%H%M%SZ")
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utc(text: &str) -> i64 {
        DateTime::parse_from_rfc3339(text).unwrap().timestamp()
    }

    fn file(body: &str) -> String {
        format!("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n{body}\r\nEND:VCALENDAR\r\n")
    }

    fn all(body: &str) -> Vec<Entry> {
        entries(
            &file(body),
            utc("2026-01-01T00:00:00Z"),
            utc("2027-12-31T00:00:00Z"),
        )
    }

    #[test]
    fn an_assignment_reads_whole() {
        let found = all(
            "BEGIN:VEVENT\r\nUID:event-assignment-7\r\nDTSTART;VALUE=DATE-TIME:20261218T045900Z\r\nDTEND:20261218T045900Z\r\nSUMMARY:Essay 2\\, draft [HIST 10\r\n 1]\r\nDESCRIPTION:Read ch. 3\\nThen write.\r\nURL:https://school.example/a?b=1:2\r\nBEGIN:VALARM\r\nSUMMARY:not this\r\nEND:VALARM\r\nEND:VEVENT",
        );
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].title, "Essay 2, draft [HIST 101]");
        assert_eq!(found[0].notes, "Read ch. 3\nThen write.");
        assert_eq!(found[0].url, "https://school.example/a?b=1:2");
        assert_eq!(found[0].start, utc("2026-12-18T04:59:00Z"));
    }

    #[test]
    fn a_class_repeats_over_a_clock_change_and_skips_what_it_leaves_out() {
        let found = all(
            "BEGIN:VEVENT\r\nUID:c\r\nSUMMARY:Biology\r\nDTSTART;TZID=America/New_York:20261026T100000\r\nDTEND;TZID=America/New_York:20261026T105000\r\nRRULE:FREQ=WEEKLY;BYDAY=MO,WE;UNTIL=20261111T235959Z\r\nEXDATE;TZID=America/New_York:20261028T100000\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:c\r\nSUMMARY:Biology (moved)\r\nRECURRENCE-ID;TZID=America/New_York:20261104T100000\r\nDTSTART;TZID=America/New_York:20261104T130000\r\nDTEND;TZID=America/New_York:20261104T135000\r\nEND:VEVENT",
        );
        let times: Vec<(i64, &str)> = found.iter().map(|e| (e.start, e.title.as_str())).collect();
        assert_eq!(
            times,
            [
                (utc("2026-10-26T14:00:00Z"), "Biology"),
                // The clocks went back on 1 November: still ten in the morning.
                (utc("2026-11-02T15:00:00Z"), "Biology"),
                (utc("2026-11-04T18:00:00Z"), "Biology (moved)"),
                (utc("2026-11-09T15:00:00Z"), "Biology"),
                (utc("2026-11-11T15:00:00Z"), "Biology"),
            ]
        );
        assert_eq!(found[0].end - found[0].start, 50 * 60);
    }

    #[test]
    fn monthly_yearly_and_counted_rules() {
        let on = |rule: &str, start: &str| -> Vec<String> {
            all(&format!(
                "BEGIN:VEVENT\r\nUID:r\r\nSUMMARY:x\r\nDTSTART:{start}\r\nRRULE:{rule}\r\nEND:VEVENT"
            ))
            .iter()
            .map(|e| stamp(e.start)[..8].to_string())
            .collect()
        };
        assert_eq!(
            on("FREQ=MONTHLY;BYDAY=-1FR;COUNT=3", "20260130T120000Z"),
            ["20260130", "20260227", "20260327"]
        );
        // The 31st of a month that has none is skipped.
        assert_eq!(
            on("FREQ=MONTHLY;COUNT=3", "20260131T120000Z"),
            ["20260131", "20260331", "20260531"]
        );
        assert_eq!(
            on("FREQ=DAILY;INTERVAL=2;COUNT=3", "20260101T120000Z"),
            ["20260101", "20260103", "20260105"]
        );
        assert_eq!(
            on("FREQ=YEARLY", "20260704T120000Z"),
            ["20260704", "20270704"]
        );
        // One that isn't understood is there once, not guessed at.
        assert_eq!(
            on("FREQ=MONTHLY;BYSETPOS=2", "20260704T120000Z"),
            ["20260704"]
        );
        assert_eq!(
            on("FREQ=SECONDLY", "20260704T120000Z"),
            Vec::<String>::new()
        );
    }

    #[test]
    fn cancelled_done_and_whole_day_ones() {
        let found = all(
            "BEGIN:VEVENT\r\nUID:1\r\nSUMMARY:Off\r\nSTATUS:CANCELLED\r\nDTSTART:20260101T120000Z\r\nEND:VEVENT\r\nBEGIN:VTODO\r\nUID:2\r\nSUMMARY:Handed in\r\nSTATUS:COMPLETED\r\nDUE:20260102T120000Z\r\nEND:VTODO\r\nBEGIN:VTODO\r\nUID:3\r\nSUMMARY:Lab report\r\nDUE;VALUE=DATE:20260203\r\nEND:VTODO",
        );
        assert_eq!(found.len(), 1);
        assert!(found[0].todo && found[0].all_day && found[0].title == "Lab report");
        assert_eq!(found[0].start, found[0].end);
    }

    /// A file made to be slow or to break the reader: bounded, and no panic.
    #[test]
    fn a_hostile_file_does_no_harm() {
        for body in [
            "BEGIN:VEVENT\r\nDTSTART:99999999T999999Z\r\nEND:VEVENT",
            "BEGIN:VEVENT\r\nUID:x\r\nDTSTART:00010101T000000Z\r\nRRULE:FREQ=DAILY\r\nEND:VEVENT",
            "BEGIN:VEVENT\r\nUID:x\r\nDTSTART:20260101T000000Z\r\nRRULE:FREQ=YEARLY;INTERVAL=1000;BYMONTH=2;BYMONTHDAY=31\r\nEND:VEVENT",
            "BEGIN:VEVENT\r\nUID:x\r\nDTSTART:20260101T000000Z\r\nRRULE:FREQ=WEEKLY;BYDAY=é\r\nEND:VEVENT",
            "BEGIN:VEVENT\r\nUID:x\r\nDTSTART:20260101T000000Z\r\nDURATION:P99999999999999999999W\r\nEND:VEVENT",
            "END:VEVENT\r\nBEGIN:VEVENT\r\nBEGIN:VEVENT\r\n;;;:::\r\n\"",
            "BEGIN:VEVENT\r\nUID:x\r\nDTSTART;TZID=\"\":20260101T000000\r\nEND:VEVENT",
            "BEGIN:VEVENT\r\nUID:x\r\nDTSTART:20260101T000000Z\r\nRRULE:FREQ=DAILY;UNTIL=+262142 1231\r\nEND:VEVENT",
            "BEGIN:VEVENT\r\nUID:x\r\nDTSTART:+262142 1231\r\nRRULE:FREQ=WEEKLY;BYDAY=MO\r\nEND:VEVENT",
            "BEGIN:VEVENT\r\nUID:x\r\nDTSTART:-262143 0101\r\nRRULE:FREQ=WEEKLY;BYDAY=MO\r\nEND:VEVENT",
            "BEGIN:VEVENT\r\nUID:x\r\nDTSTART:20260101T000000Z\r\nDURATION:P15250284452471W\r\nRRULE:FREQ=WEEKLY;INTERVAL=1000\r\nEND:VEVENT",
        ] {
            let _ = all(body);
        }
        // Rules made to be slow: a list without end, and thousands that never come round.
        let started = std::time::Instant::now();
        let long = vec!["1MO"; 200_000].join(",");
        let _ = all(&format!(
            "BEGIN:VEVENT\r\nUID:x\r\nDTSTART:20260101T000000Z\r\nRRULE:FREQ=MONTHLY;BYDAY={long}\r\nEND:VEVENT"
        ));
        let never = "BEGIN:VEVENT\r\nUID:x\r\nDTSTART:19000101T000000Z\r\nRRULE:FREQ=MONTHLY;BYMONTH=2;BYMONTHDAY=30\r\nEND:VEVENT\r\n";
        let _ = all(&never.repeat(MOST_EVENTS));
        // A zone's name as long as the dates that are all in it.
        let (slashes, dates) = ("/".repeat(2_000_000), "20260101T000000,".repeat(120_000));
        let _ = all(&format!(
            "BEGIN:VEVENT\r\nUID:x\r\nDTSTART:20260101T000000Z\r\nEXDATE;TZID={slashes}:{dates}\r\nRDATE;TZID={slashes}:{dates}\r\nEND:VEVENT"
        ));
        assert!(started.elapsed() < std::time::Duration::from_secs(30));
        // One long note, over and over: cut, and once for each time.
        let (notes, again) = ("é".repeat(1_000_000), "20260102T000000Z,".repeat(5000));
        let found = all(&format!(
            "BEGIN:VEVENT\r\nUID:x\r\nDTSTART:20260101T000000Z\r\nDESCRIPTION:{notes}\r\nRDATE:{again}\r\nEND:VEVENT"
        ));
        assert_eq!(found.len(), 2);
        assert!(
            found
                .iter()
                .all(|e| e.notes.chars().count() == LONGEST_NOTES)
        );
        assert!(!is_calendar("<html>"));
        assert!(is_calendar("\u{feff}begin:vcalendar\r\n"));
        assert!(!is_calendar("BEGIN:VCALENDé"));
    }
}
