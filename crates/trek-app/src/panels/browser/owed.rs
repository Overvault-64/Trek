//! WebKit's completion handlers that Trek keeps to call later (macOS): an `alert` waiting for the
//! bar above the page, a passkey request for its card, an extension's `tabs.create` for its tab.
//!
//! Each is owed exactly one call. WebKit raises an Objective-C exception when one of its
//! `WKUIDelegate` handlers is let go of uncalled ("Completion handler passed to … was not
//! called"), and an exception can't pass through Rust. Out of a thread-local's destructor, as
//! Trek exited with a page's `alert` still up, it aborted the app (Sentry TREK-DESKTOP-F, on the
//! quit that installed an update). So every handler Trek keeps is an [`Owed`]: dropped before
//! it's paid, it's called with its refusal first, and nothing that call raises leaves the drop.

use block2::{Block, RcBlock};
use std::panic::AssertUnwindSafe;

/// A completion handler owed one call, and the answer it gets if it's dropped before then.
pub struct Owed<F: ?Sized + 'static> {
    block: Option<RcBlock<F>>,
    refuse: fn(&Block<F>),
}

impl<F: ?Sized + 'static> Owed<F> {
    /// `block`, answered with `refuse` if it's dropped before [`Owed::pay`]. That can be as the
    /// thread's locals are torn down at exit, so `refuse` reaches no thread-local (nor `tracing`,
    /// whose formatter keeps one): it only calls the block.
    pub fn new(block: RcBlock<F>, refuse: fn(&Block<F>)) -> Self {
        Self {
            block: Some(block),
            refuse,
        }
    }

    /// The handler, for the caller to call now: its answer is the caller's from here.
    pub fn pay(mut self) -> RcBlock<F> {
        self.block
            .take()
            .expect("only `pay` and the drop take the block, and each takes `self`")
    }
}

impl<F: ?Sized + 'static> Drop for Owed<F> {
    fn drop(&mut self) {
        if let Some(block) = self.block.take() {
            let refuse = self.refuse;
            // Let go of inside, too: an uncalled handler raises as it's released.
            contained(move || {
                refuse(&block);
                drop(block);
            });
        }
    }
}

/// Run `f`, a call into Objective-C from a drop, so that nothing unwinds out of it: neither an
/// Objective-C exception nor a panic. Whether it ran to its end.
fn contained(f: impl FnOnce()) -> bool {
    let run = AssertUnwindSafe(|| objc2::exception::catch(AssertUnwindSafe(f)).is_ok());
    std::panic::catch_unwind(run).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2::msg_send;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject};
    use objc2_foundation::NSString;
    use std::cell::{Cell, RefCell};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicIsize, Ordering};

    /// What WebKit's `CompletionHandlerCallChecker` does: released without having been called,
    /// it raises an Objective-C exception.
    struct Checker {
        called: Cell<bool>,
    }

    impl Drop for Checker {
        fn drop(&mut self) {
            if !self.called.get() {
                objc2::exception::throw(exception("Completion handler was not called"));
            }
        }
    }

    fn exception(reason: &str) -> Retained<objc2::exception::Exception> {
        let class = AnyClass::get(c"NSException").expect("Foundation's NSException");
        let name = NSString::from_str("NSInternalInconsistencyException");
        let reason = NSString::from_str(reason);
        let made: Option<Retained<AnyObject>> = unsafe {
            msg_send![class, exceptionWithName: &*name, reason: &*reason, userInfo: std::ptr::null::<AnyObject>()]
        };
        let made = made.expect("an NSException");
        // SAFETY: an NSException is what objc2's `Exception` stands for.
        unsafe { Retained::cast_unchecked(made) }
    }

    /// A decision handler as WebKit hands one over (`requestMediaCapturePermission…`), and where
    /// its answer lands.
    fn checked_handler() -> (RcBlock<dyn Fn(isize)>, Arc<AtomicIsize>) {
        let answered = Arc::new(AtomicIsize::new(0));
        let checker = Checker {
            called: Cell::new(false),
        };
        let seen = answered.clone();
        let block = RcBlock::new(move |decision: isize| {
            seen.store(decision, Ordering::SeqCst);
            checker.called.set(true);
        });
        (block, answered)
    }

    const DENY: isize = 2;
    const GRANT: isize = 1;

    fn deny(b: &Block<dyn Fn(isize)>) {
        b.call((DENY,));
    }

    #[test]
    fn dropped_before_its_answer_it_is_refused() {
        let (block, answered) = checked_handler();
        drop(Owed::new(block, deny));
        assert_eq!(answered.load(Ordering::SeqCst), DENY);
    }

    #[test]
    fn paid_its_answer_is_the_callers() {
        let (block, answered) = checked_handler();
        let owed = Owed::new(block, deny);
        owed.pay().call((GRANT,));
        assert_eq!(answered.load(Ordering::SeqCst), GRANT);
    }

    #[test]
    fn a_refusal_that_raises_stays_in_the_drop() {
        let block: RcBlock<dyn Fn(isize)> = RcBlock::new(|_| {
            objc2::exception::throw(exception("refused twice"));
        });
        assert!(!contained(|| deny(&block)));
        // And as a drop: nothing unwinds out of it.
        drop(Owed::new(block, deny));
    }

    #[test]
    fn a_refusal_that_panics_stays_in_the_drop() {
        let (block, answered) = checked_handler();
        let owed = Owed::new(block, |b| {
            b.call((DENY,));
            panic!("after its answer");
        });
        drop(owed);
        assert_eq!(answered.load(Ordering::SeqCst), DENY);
    }

    /// The crash, in a child process of this test binary: a handler kept in a thread-local, still
    /// waiting when `exit` tears the thread's locals down (as it did on the main thread after
    /// `-[NSApplication terminate:]`), inside a `catch_unwind` as Trek's `main` is.
    fn exit_with_one_waiting(how: &str) -> std::process::Output {
        let name = module_path!()
            .split_once("::")
            .map_or(module_path!(), |(_, rest)| rest)
            .to_string()
            + "::child";
        std::process::Command::new(std::env::current_exe().expect("the test binary"))
            .args(["--exact", &name, "--nocapture", "--test-threads", "1"])
            .env(CHILD, how)
            .output()
            .expect("the child runs")
    }

    const CHILD: &str = "TREK_OWED_CHILD";

    /// What `exit_with_one_waiting` runs; nothing in a test run of its own.
    #[test]
    fn child() {
        thread_local! {
            static BARE: RefCell<Vec<RcBlock<dyn Fn(isize)>>> = const { RefCell::new(Vec::new()) };
            static KEPT: RefCell<Vec<Owed<dyn Fn(isize)>>> = const { RefCell::new(Vec::new()) };
        }
        let Some(how) = std::env::var_os(CHILD) else {
            return;
        };
        let _ = std::panic::catch_unwind(move || {
            let (block, _) = checked_handler();
            let block = RcBlock::new(move |decision: isize| {
                block.call((decision,));
                eprintln!("answered {decision}");
            });
            if how == "bare" {
                BARE.with_borrow_mut(|k| k.push(block));
            } else {
                KEPT.with_borrow_mut(|k| k.push(Owed::new(block, deny)));
            }
            std::process::exit(0);
        });
    }

    #[test]
    fn kept_bare_it_aborts_the_app_as_it_exits() {
        let out = exit_with_one_waiting("bare");
        let stderr = String::from_utf8_lossy(&out.stderr);
        use std::os::unix::process::ExitStatusExt as _;
        assert_eq!(
            out.status.signal(),
            Some(6),
            "SIGABRT, as in the crash; it said:\n{stderr}"
        );
        assert!(
            stderr.contains("thread local panicked on drop"),
            "Rust's abort for a thread-local's destructor that unwound, as the crash's stack had \
             it; it said:\n{stderr}"
        );
    }

    #[test]
    fn owed_it_is_refused_and_the_app_exits() {
        let out = exit_with_one_waiting("owed");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "a clean exit; it said:\n{stderr}");
        assert!(
            stderr.contains(&format!("answered {DENY}")),
            "it said:\n{stderr}"
        );
    }
}
