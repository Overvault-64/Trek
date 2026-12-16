//! Where the staff's files are written: one thread, in the order asked, as both the state
//! ([`super::bus::save`]) and the trail ([`super::trail::append`]) seal what they write in the
//! Keychain, which may take seconds and so never holds up the window. Reading either waits for
//! what was asked to be written first.

use std::sync::{OnceLock, mpsc};
use std::time::Duration;

type Job = Box<dyn FnOnce() + Send>;

thread_local! {
    static WRITER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn queue() -> &'static mpsc::Sender<Job> {
    static QUEUE: OnceLock<mpsc::Sender<Job>> = OnceLock::new();
    QUEUE.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Job>();
        let started = std::thread::Builder::new()
            .name("staff-writer".into())
            .spawn(move || {
                WRITER.set(true);
                for job in rx {
                    // One that fails doesn't take the next with it.
                    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
                }
            });
        if let Err(e) = started {
            tracing::warn!("couldn't start the staff's writer: {e}");
        }
        tx
    })
}

/// Do `job` after what was asked before it, off this thread.
pub fn later(job: impl FnOnce() + Send + 'static) {
    // A test's own data folder is its thread's.
    let dir = crate::paths::thread_dir();
    let job: Job = Box::new(move || {
        crate::paths::set_thread_dir(dir);
        job();
    });
    if let Err(mpsc::SendError(job)) = queue().send(job) {
        job();
    }
}

/// Wait until everything asked for so far is written.
pub fn flush() {
    if let Some(done) = written() {
        let _ = done.recv();
    }
}

/// The same, `most` at most: a Keychain that waits on the owner doesn't keep Trek from quitting.
pub fn flush_within(most: Duration) {
    if let Some(done) = written() {
        let _ = done.recv_timeout(most);
    }
}

/// Closes once everything asked for so far is written. `None`: there's nothing to wait for.
fn written() -> Option<mpsc::Receiver<()>> {
    if WRITER.get() {
        return None;
    }
    let (tx, rx) = mpsc::channel::<()>();
    (queue().send(Box::new(move || drop(tx))).is_ok()).then_some(rx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn it_writes_in_order_and_flush_waits() {
        let out = Arc::new(Mutex::new(vec![]));
        for i in 0..50 {
            let out = out.clone();
            later(move || {
                if i == 7 {
                    panic!("one that fails (expected here)");
                }
                flush();
                out.lock().unwrap().push(i);
            });
        }
        flush();
        let want: Vec<i32> = (0..50).filter(|i| *i != 7).collect();
        assert_eq!(*out.lock().unwrap(), want);
    }
}
