//! The helper itself: its own process as far as macOS's permissions go, answering one request
//! from Trek and nobody else.

mod caller;
mod events;
mod messages;
mod own;
mod people;

use objc2::rc::Retained;
use objc2_foundation::{NSDate, NSString};
use std::io::{Read, Write};
use std::os::fd::FromRawFd;
use std::time::Duration;
use trek_apple::{Answer, Failure, LONGEST, Outcome, Part, Permission, Permissions, Request};

/// How long the owner may take over macOS's prompt.
const ASKED: Duration = Duration::from_secs(5 * 60);

pub fn run() {
    // First as a process macOS holds responsible for itself, so that what the owner allows is
    // Trek Bots' and not Trek's (nor the other way round).
    if let Err(why) = own::be_responsible() {
        eprintln!("trek-apple: {why}");
        std::process::exit(1);
    }
    // SAFETY: descriptor 0 is this process's standard input, used by nothing else here.
    let mut socket = unsafe { std::os::unix::net::UnixStream::from_raw_fd(0) };
    let outcome = request(&mut socket).and_then(answer);
    let mut line = serde_json::to_string(&outcome).unwrap_or_default();
    line.push('\n');
    let _ = socket.write_all(line.as_bytes());
    let _ = socket.flush();
}

/// The one request on the socket, once it's sure that Trek wrote it.
fn request(socket: &mut std::os::unix::net::UnixStream) -> Result<Request, Failure> {
    // Nobody but Trek gets a word out of it, whatever they wrote.
    caller::is_trek(socket)?;
    let _ = socket.set_read_timeout(Some(Duration::from_secs(20)));
    let mut line = Vec::new();
    let mut chunk = [0u8; 8192];
    while !line.contains(&b'\n') {
        let n = socket
            .read(&mut chunk)
            .map_err(|e| Failure::Other(e.to_string()))?;
        if n == 0 || line.len() + n > LONGEST {
            return Err(Failure::Other("The request wasn't whole.".into()));
        }
        line.extend_from_slice(&chunk[..n]);
    }
    // The line is all there is: something after it means someone else writes here too.
    if line.last() != Some(&b'\n') || line.iter().filter(|b| **b == b'\n').count() != 1 {
        return Err(Failure::NotTrek);
    }
    // Who wrote last, now that it's read, and that nothing has come since.
    caller::is_trek(socket)?;
    if caller::waiting(socket) {
        return Err(Failure::NotTrek);
    }
    serde_json::from_slice(&line).map_err(|e| Failure::Other(e.to_string()))
}

fn answer(request: Request) -> Outcome {
    if let Some(part) = request.part() {
        let mut now = permission(part);
        // Messages says nothing until it runs.
        if part == Part::Messages && now == Permission::Unknown {
            messages::open();
            now = permission(part);
        }
        if now != Permission::Allowed {
            return Err(Failure::Permission(part, now));
        }
    }
    match request {
        Request::Permissions => Ok(Answer::Permissions(Permissions {
            contacts: permission(Part::Contacts),
            calendar: permission(Part::Calendar),
            reminders: permission(Part::Reminders),
            messages: permission(Part::Messages),
        })),
        Request::Ask { part } => {
            if matches!(permission(part), Permission::NotAsked | Permission::Unknown) {
                match part {
                    Part::Contacts => people::ask(ASKED),
                    Part::Calendar => events::ask(false, ASKED),
                    Part::Reminders => events::ask(true, ASKED),
                    Part::Messages => messages::ask(),
                }
            }
            answer(Request::Permissions)
        }
        Request::FindPeople { query } => people::find(&query).map(Answer::People),
        Request::WhoHas { address } => people::who_has(&address).map(Answer::People),
        Request::SendText(text) => messages::send(&text).map(|()| Answer::Done),
        other => events::answer(other),
    }
}

fn permission(part: Part) -> Permission {
    match part {
        Part::Contacts => people::permission(),
        Part::Calendar => events::permission(false),
        Part::Reminders => events::permission(true),
        Part::Messages => messages::permission(),
    }
}

/// The status EventKit and Contacts share: 0 not asked, 1 restricted, 2 denied, 3 all of it;
/// 4 is some of it (adding events only, some contacts), which isn't enough for what the owner
/// switched on, and is changed in the same place in System Settings.
fn status(raw: isize) -> Permission {
    match raw {
        0 => Permission::NotAsked,
        1 => Permission::Restricted,
        3 => Permission::Allowed,
        _ => Permission::Denied,
    }
}

fn ns(text: &str) -> Retained<NSString> {
    NSString::from_str(text)
}

fn words(text: Option<Retained<NSString>>) -> String {
    text.map(|t| t.to_string()).unwrap_or_default()
}

fn date(at: i64) -> Retained<NSDate> {
    NSDate::dateWithTimeIntervalSince1970(at as f64)
}

fn seconds(date: &NSDate) -> i64 {
    date.timeIntervalSince1970().floor() as i64
}
