//! Work that asks the store and that nobody waits on, done in the order it came on a thread of
//! its own: the lines of the audit log and of the staff's trail. Each line's hash goes into the
//! store, which can take seconds, and lines are written as things happen in the window.
//!
//! Whoever reads what it writes calls [`settle`] first, so nothing written before is missed.

use std::cell::Cell;
use std::sync::{LazyLock, Mutex, PoisonError, mpsc};

type Job = Box<dyn FnOnce() + Send>;

static QUEUE: LazyLock<Mutex<mpsc::Sender<Job>>> = LazyLock::new(|| {
    let (jobs, queued) = mpsc::channel::<Job>();
    let worker = move || {
        HERE.set(true);
        while let Ok(job) = queued.recv() {
            // One that panicked (the panic hook has said so) doesn't end the ones after it.
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
        }
    };
    let name = std::thread::Builder::new().name("trek-logs".into());
    if let Err(e) = name.spawn(worker) {
        tracing::error!("couldn't start the thread that writes Trek's logs: {e}");
    }
    Mutex::new(jobs)
});

thread_local! {
    /// Set on the thread that does it all.
    static HERE: Cell<bool> = const { Cell::new(false) };
}

/// Do `job` after everything that came before it, in the caller's data folder.
pub fn push(job: impl FnOnce() + Send + 'static) {
    let here = crate::paths::here();
    let job: Job = Box::new(move || here.run(job));
    let sent = QUEUE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .send(job);
    // No thread to do it: it's done here and now rather than not at all.
    if let Err(mpsc::SendError(job)) = sent {
        job();
    }
}

/// Wait until everything that came before this is done. (One of the jobs asking has had it.)
pub fn settle() {
    if HERE.get() {
        return;
    }
    let (done, waits) = mpsc::channel();
    push(move || {
        let _ = done.send(());
    });
    let _ = waits.recv();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn its_done_in_order_and_in_the_callers_folder() {
        let here = std::env::temp_dir().join("trek-later-tests");
        crate::paths::isolate(std::env::temp_dir().join("trek-core-tests"));
        crate::paths::isolate_thread(here.clone());
        let did = Arc::new(Mutex::new(vec![]));
        for n in 0..20 {
            let did = did.clone();
            push(move || {
                did.lock().unwrap().push((n, crate::paths::data_dir()));
                // The ones after it still come.
                assert_ne!(n, 3, "one that panics");
            });
        }
        settle();
        let did = did.lock().unwrap();
        assert!(did.iter().map(|(n, _)| *n).eq(0..20));
        assert!(did.iter().all(|(_, folder)| *folder == here));
    }
}
