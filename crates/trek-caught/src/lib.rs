//! Panics Trek catches on purpose, to go on without what failed: a parser's bug, a job in a queue.
//!
//! The panic hook runs before anything catches the panic, so it can't tell one of these from one
//! that ends Trek, and told the user of a crash that never was. [`caught`] says so beforehand, and
//! the hook asks [`on_purpose`]. A plain `catch_unwind` stays right where the panic goes on after
//! (`resume_unwind`), and in tests.

use std::any::Any;
use std::cell::Cell;
use std::panic::{AssertUnwindSafe, PanicHookInfo, catch_unwind};
use std::sync::{Mutex, PoisonError};

thread_local! {
    /// How many [`caught`]s this thread is inside of.
    static INSIDE: Cell<usize> = const { Cell::new(0) };
    /// The hook is at work on a panic that [`quiet_repeats`] let through.
    static LET_THROUGH: Cell<bool> = const { Cell::new(false) };
}

/// Run `f` and catch a panic in it, which leaves no crash note. It's logged and reported the
/// first time in a run that it comes from its place in the code (see [`quiet_repeats`]).
///
/// The caller must not use what `f` may have left half done, as with `AssertUnwindSafe`.
pub fn caught<T>(f: impl FnOnce() -> T) -> Result<T, Box<dyn Any + Send>> {
    struct Leave;
    impl Drop for Leave {
        fn drop(&mut self) {
            INSIDE.set(INSIDE.get() - 1);
        }
    }
    INSIDE.set(INSIDE.get() + 1);
    let _leave = Leave;
    catch_unwind(AssertUnwindSafe(f))
}

/// Whether a panic on this thread, now, is one [`caught`] catches. For the panic hook.
pub fn on_purpose() -> bool {
    INSIDE.get() > 0
}

/// Put a hook around the panic hook that's there: it keeps to itself a panic caught on purpose
/// from a place that had one before in this run. A live answer is parsed again with every word,
/// and each time would write the log, a report, and wait for that to be sent. Call it again after
/// something else has put its own hook around (Sentry), so that one is spared too.
pub fn quiet_repeats() {
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if LET_THROUGH.get() {
            return hook(info);
        }
        if on_purpose() && !first_from(info) {
            return;
        }
        LET_THROUGH.set(true);
        hook(info);
        LET_THROUGH.set(false);
    }));
}

/// Whether this is the first panic caught on purpose from its place.
fn first_from(info: &PanicHookInfo<'_>) -> bool {
    static SEEN: Mutex<Vec<(String, u32, u32)>> = Mutex::new(Vec::new());
    let Some(at) = info.location() else {
        return true;
    };
    let place = (at.file().to_string(), at.line(), at.column());
    let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    let first = !seen.contains(&place);
    if first {
        seen.push(place);
    }
    first
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_panic_inside_is_on_purpose() {
        assert!(!on_purpose());
        assert_eq!(caught(|| (on_purpose(), 7)).unwrap(), (true, 7));
        assert!(!on_purpose());
        let nested = caught(|| {
            assert!(caught(|| panic!("inner")).is_err());
            assert!(on_purpose(), "still inside the outer one");
            panic!("outer");
        });
        assert!(nested.is_err());
        assert!(!on_purpose(), "a panic leaves it too");
        // Another thread's panic isn't caught here.
        caught(|| assert!(!std::thread::spawn(on_purpose).join().unwrap())).unwrap();
    }

    /// The hook is the process's, so this is the one test that sets it.
    #[test]
    fn the_same_place_reaches_the_hook_once() {
        thread_local! { static HEARD: Cell<usize> = const { Cell::new(0) }; }
        let before = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| HEARD.set(HEARD.get() + 1)));
        quiet_repeats();
        // As after Sentry put its hook around: asking twice counts a panic once.
        quiet_repeats();
        for _ in 0..3 {
            assert!(caught(|| panic!("one place")).is_err());
        }
        let repeated = HEARD.get();
        assert!(caught(|| panic!("another place")).is_err());
        let other = HEARD.get();
        for _ in 0..2 {
            assert!(catch_unwind(|| panic!("not on purpose")).is_err());
        }
        let plain = HEARD.get();
        std::panic::set_hook(before);
        assert_eq!((repeated, other, plain), (1, 2, 4));
    }
}
