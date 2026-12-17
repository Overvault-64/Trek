//! A stand-in for Google, for tests and the verify app: Google's servers are known by their
//! addresses, so those stay as they are everywhere and are swapped here, at the last moment, for
//! a server on this computer. A release build has no such thing: [`at`] gives back what it got.

use std::borrow::Cow;

/// Where to ask for `url`: there, or at the stand-in when one is set and it's an address of
/// Google's (`https://gmailmcp.googleapis.com/mcp/v1` is then
/// `http://127.0.0.1:1234/gmailmcp.googleapis.com/mcp/v1`).
#[cfg(not(any(test, feature = "stand-ins")))]
pub(crate) fn at(url: &str) -> Cow<'_, str> {
    Cow::Borrowed(url)
}

#[cfg(any(test, feature = "stand-ins"))]
pub(crate) fn at(url: &str) -> Cow<'_, str> {
    let base = BASE.lock().unwrap_or_else(|e| e.into_inner());
    let Some((base, rest)) = base.as_deref().zip(url.strip_prefix("https://")) else {
        return Cow::Borrowed(url);
    };
    let host = rest.split(['/', '?']).next().unwrap_or_default();
    let another = || *ANOTHER.lock().unwrap_or_else(|e| e.into_inner()) == Some(host);
    match host.ends_with(".googleapis.com") || host == "accounts.google.com" || another() {
        true => Cow::Owned(format!("{base}/{rest}")),
        false => Cow::Borrowed(url),
    }
}

/// Whether Google may be asked by itself, with no click that led there: never from a test or the
/// verify app with no stand-in set.
pub(crate) fn may_ask_google() -> bool {
    #[cfg(any(test, feature = "stand-ins"))]
    return BASE.lock().unwrap_or_else(|e| e.into_inner()).is_some();
    #[cfg(not(any(test, feature = "stand-ins")))]
    true
}

#[cfg(any(test, feature = "stand-ins"))]
static BASE: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

#[cfg(any(test, feature = "stand-ins"))]
static ANOTHER: std::sync::Mutex<Option<&str>> = std::sync::Mutex::new(None);

/// Have the stand-in answer for `host` too (`mcp.linear.app`), a listed server's that isn't
/// Google's, or no longer.
#[cfg(any(test, feature = "stand-ins"))]
pub fn another(host: Option<&'static str>) {
    *ANOTHER.lock().unwrap_or_else(|e| e.into_inner()) = host;
}

/// Have Google's addresses answered by the server at `base` (`http://127.0.0.1:1234`), or by
/// Google again.
#[cfg(any(test, feature = "stand-ins"))]
pub fn google(base: Option<&str>) {
    *BASE.lock().unwrap_or_else(|e| e.into_inner()) = base.map(str::to_string);
}

/// What Trek asked Google for, for the app `id`, until 0.4.82: more than it does now. Sign-ins
/// from then are still around, and go on working.
#[cfg(any(test, feature = "stand-ins"))]
pub fn scope_before(id: &str) -> String {
    let names: &[&str] = match id {
        "gmail" => &["gmail.readonly", "gmail.compose", "gmail.modify"],
        "googledrive" => &["drive.readonly", "drive.file"],
        "googledocs" => &["drive.readonly", "drive.file", "documents"],
        "googlesheets" => &["drive.readonly", "drive.file", "spreadsheets"],
        "googleslides" => &["drive.readonly", "drive.file", "presentations"],
        "googlecalendar" => &[
            "calendar.calendarlist.readonly",
            "calendar.events.freebusy",
            "calendar.events.readonly",
            "calendar.events",
        ],
        _ => &[],
    };
    (names.iter())
        .map(|n| format!("https://www.googleapis.com/auth/{n}"))
        .collect::<Vec<_>>()
        .join(" ")
}
