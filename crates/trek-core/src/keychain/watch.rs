//! The store can take seconds to answer (the Keychain behind macOS's own prompts, a secret
//! service just waking), and a call on the window's thread stops the whole window for that long:
//! 6.6 s on 14 December 2026. So nothing calls it there. In a build for tests or development the
//! window's thread says which it is ([`window_thread`]), and a call from it fails the test that
//! made it, or is an error in the log of an app being tried out. A release checks nothing.
//!
//! The few that stay say so where they are ([`super::stays`]), each with its reason in
//! [`super::Stays`]. `TREK_KEYCHAIN_LIST=<file>` writes each call there instead, and nothing
//! fails: all of them at once, where a test stops at its first.

use std::backtrace::Backtrace;
use std::cell::{Cell, RefCell};

/// What to do about a call from the window's thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Caught {
    /// Panic, so the test that made it fails.
    Fails,
    /// An error in the log.
    Logged,
}

type OnIt = Box<dyn Fn() -> bool>;

thread_local! {
    static WINDOW: RefCell<Option<(OnIt, Caught)>> = const { RefCell::new(None) };
    static STAYS: Cell<bool> = const { Cell::new(false) };
}

/// This thread is the window's while `on_it` says so: always in an app; in a test, whose
/// background work runs on the same thread, when that isn't what's running.
pub fn window_thread(on_it: impl Fn() -> bool + 'static, caught: Caught) {
    WINDOW.with(|w| *w.borrow_mut() = Some((Box::new(on_it), caught)));
}

/// `f`'s calls may stay on the window's thread.
pub(super) fn staying<T>(f: impl FnOnce() -> T) -> T {
    /// As it was, also when `f` panics.
    struct Before(bool);
    impl Drop for Before {
        fn drop(&mut self) {
            STAYS.set(self.0);
        }
    }
    let _before = Before(STAYS.replace(true));
    f()
}

/// Whether this is the window's thread now, and what a call from it comes to.
pub fn on_it() -> Option<Caught> {
    WINDOW.with(|w| {
        (w.borrow().as_ref())
            .filter(|(on_it, _)| on_it())
            .map(|(_, caught)| *caught)
    })
}

/// `what` is about to be done to `account` in the store.
pub(super) fn called(what: &str, account: &str) {
    if STAYS.get() {
        return;
    }
    let Some(caught) = on_it() else { return };
    // In full: the short form names files from the folder it runs in (`./src/…` in a test), which
    // says nothing about whose they are.
    let trace = format!("{:#}", Backtrace::force_capture());
    // Without line info, Windows names the nearest public function before each frame: a test's own
    // call would pass for the app's.
    if cfg!(windows) && !has_lines(&trace) {
        return;
    }
    let path = app_lines(&trace);
    // A test that reads or plants a secret itself isn't the app.
    if path.is_empty() {
        return;
    }
    let path = path.join(" < ");
    if let Some(list) = std::env::var_os("TREK_KEYCHAIN_LIST") {
        use std::io::Write as _;
        let line = format!("{what}\t{account}\t{path}\n");
        if let Ok(mut f) = (std::fs::OpenOptions::new().create(true).append(true)).open(list) {
            let _ = f.write_all(line.as_bytes());
        }
        return;
    }
    let said = format!(
        "{what} {account:?} in the store ran on the window's thread, which waits for it: do it on \
         a background task (keychain/watch.rs). Called from {path}"
    );
    match caught {
        Caught::Fails => panic!("{said}"),
        Caught::Logged => tracing::error!("{said}"),
    }
}

/// Where in Trek's window `trace` came through, nearest first; a test's own calls (`tests/`) go
/// through none of it. By line where the build has them, else by function: CI builds its tests
/// without debug info.
fn app_lines(trace: &str) -> Vec<String> {
    let mut lines = if has_lines(trace) {
        by_line(&trace.replace('\\', "/"))
    } else {
        by_name(trace)
    };
    lines.dedup();
    lines.truncate(8);
    lines
}

/// Whether the build that made `trace` has line info: this module's own callers show theirs.
fn has_lines(trace: &str) -> bool {
    ["trek-core/src/keychain", "trek-core\\src\\keychain"]
        .iter()
        .any(|file| trace.contains(file))
}

/// "             at /w/crates/trek-app/src/workspace/mcp.rs:10:5", without the column.
fn by_line(trace: &str) -> Vec<String> {
    (trace.lines())
        .filter_map(|l| l.trim_start().strip_prefix("at "))
        .filter_map(|at| {
            let (_, file) = at.split_once("trek-app/src/")?;
            Some(file.rsplit_once(':').map_or(file, |(f, _)| f).to_string())
        })
        .collect()
}

/// "  12:        0x104c0d5a8 - <trek_app[bab0a2fb92e84f78]::workspace::Workspace>::reload"
fn by_name(trace: &str) -> Vec<String> {
    (trace.lines())
        .filter_map(|l| l.trim_start().split_once(": ").map(|(_, frame)| frame))
        .map(|frame| frame.split_once(" - ").map_or(frame, |(_, name)| name))
        .map(unhashed)
        .filter(|name| name.trim_start_matches('<').starts_with("trek_app::"))
        .collect()
}

/// `name` without the hash a full trace gives after each crate's name.
fn unhashed(name: &str) -> String {
    let mut parts = name.split('[');
    let mut plain = parts.next().unwrap_or_default().to_string();
    for part in parts {
        match part.split_once(']') {
            // Longer than any type in brackets that reads as one (`[f64]`).
            Some((hash, rest)) if hash.len() > 4 && hash.bytes().all(|b| b.is_ascii_hexdigit()) => {
                plain.push_str(rest);
            }
            _ => {
                plain.push('[');
                plain.push_str(part);
            }
        }
    }
    plain
}

#[cfg(test)]
mod tests {
    use super::app_lines;

    #[test]
    fn the_apps_own_lines_are_found_in_a_trace() {
        let trace = "   0:        0x104c0d5a8 - std::backtrace::Backtrace::force_capture\n                               at /rustc/x.rs:1:2\n   1:        0x104c0d5a9 - trek_core::keychain::read\n                               at /w/crates/trek-core/src/keychain.rs:400:5\n   2:        0x104c0d5aa - save\n                               at /w/crates/trek-app/src/workspace/mcp.rs:10:5\n   3:        0x104c0d5ab - add<trek_app::workspace::Workspace>\n                               at /w/crates/trek-app/src/workspace/mcp.rs:40:9\n   4:        0x104c0d5ac - mcp::a_test\n                               at /w/crates/trek-app/tests/mcp.rs:7:1\n";
        assert_eq!(
            app_lines(trace),
            ["workspace/mcp.rs:10", "workspace/mcp.rs:40"]
        );
        assert_eq!(
            app_lines(
                "   0: x\n             at C:\\w\\crates\\trek-core\\src\\keychain.rs:1:1\n   1: y\n             at C:\\w\\crates\\trek-app\\src\\wipe.rs:5:1\n"
            ),
            ["wipe.rs:5"]
        );
        let tests_own = "   0: trek_core::keychain::read\n             at ./crates/trek-core/src/keychain.rs:400:5\n   1: mcp::a_test\n             at ./crates/trek-app/tests/mcp.rs:7:1\n";
        assert!(app_lines(tests_own).is_empty());
    }

    /// As a build with `debug = 0` writes them, crates' hashes and all.
    #[test]
    fn and_its_own_functions_where_the_build_has_no_lines() {
        let trace = "   0:        0x1028d11d0 - <std[15f51b41b433de00]::backtrace::Backtrace>::create\n   1:        0x1028d11d4 - trek_core[5d2f9d3c1a7be004]::keychain::read\n   2:        0x1028d11d8 - <trek_app[bab0a2fb92e84f78]::workspace::Workspace>::reload::{closure#0}\n   3:        0x1028d13f4 - <gpui[77aa01fb92e84f78]::app::App>::update_entity::<trek_app[bab0a2fb92e84f78]::workspace::Workspace, (), mcp[1ab0a2fb92e84f78]::a_test::{closure#0}>\n   4:        0x1028d1c38 - <trek_app[bab0a2fb92e84f78]::settings_view::SettingsView as gpui[77aa01fb92e84f78]::element::Render>::render\n   5:        0x1028d1c40 - mcp[1ab0a2fb92e84f78]::a_test\n";
        assert_eq!(
            app_lines(trace),
            [
                "<trek_app::workspace::Workspace>::reload::{closure#0}",
                "<trek_app::settings_view::SettingsView as gpui::element::Render>::render"
            ]
        );
        assert!(
            app_lines("   0: trek_core[5d2f9d3c1a7be004]::keychain::read\n   1: mcp[1ab0a2fb92e84f78]::a_test\n   2: <gpui[77aa01fb92e84f78]::app::App>::update_entity::<trek_app[bab0a2fb92e84f78]::workspace::Workspace, ()>\n")
                .is_empty()
        );
        assert_eq!(
            super::unhashed("<[u8] as trek_app[bab0a2fb92e84f78]::x::Y<[f64]>>::z"),
            "<[u8] as trek_app::x::Y<[f64]>>::z"
        );
    }
}
