//! Trek: reading the clipboard without holding the window.
//!
//! What's on the clipboard may not be there yet: the app that copied it hands it over when it's
//! asked for, and with Universal Clipboard another device sends it. On macOS and Windows the read
//! waits for that, for as long as it takes, and on the main thread that froze the window. So a
//! read runs on a thread of its own. The caller gives it [`GRACE`], which an ordinary paste is well
//! within and so happens at once, as before; past that the window goes on, and the contents come
//! when they come.

use super::{ClipboardItem, ClipboardReadError};
use crate::{BackgroundExecutor, Task};
use futures::channel::oneshot;
use parking_lot::Mutex;
use std::sync::{Arc, mpsc};
use std::time::Duration;

/// How long a read may keep the caller waiting.
const GRACE: Duration = Duration::from_millis(100);

type Contents = Option<ClipboardItem>;

/// What waits for one read to end. The read holds it too, so nothing here is lost when a read of
/// something newer takes its place.
#[derive(Default)]
struct Waiting {
    callers: Vec<oneshot::Sender<Contents>>,
    /// What waits for the clipboard itself ([`ClipboardReads::after`]).
    then: Vec<Box<dyn FnOnce() + Send>>,
}

/// What [`App::read_clipboard`](crate::App::read_clipboard) found.
pub enum ClipboardRead {
    /// The clipboard answered at once.
    Now(Option<ClipboardItem>),
    /// It hasn't yet: its contents, when they come.
    Later(Task<Option<ClipboardItem>>),
}

/// The read of a platform's clipboard that's under way, if one is.
#[derive(Clone)]
pub struct ClipboardReads {
    under_way: Arc<Mutex<Option<UnderWay>>>,
    grace: Duration,
}

impl Default for ClipboardReads {
    fn default() -> Self {
        Self {
            under_way: Arc::default(),
            grace: GRACE,
        }
    }
}

struct UnderWay {
    stamp: u64,
    waiting: Arc<Mutex<Waiting>>,
}

impl ClipboardReads {
    /// What `read` gives, run on another thread. `stamp` says which contents: asked again while a
    /// read with the same one is under way, this waits for that one and starts none (a held ⌘V).
    pub fn read(
        &self,
        stamp: u64,
        executor: &BackgroundExecutor,
        read: impl FnOnce() -> Option<ClipboardItem> + Send + 'static,
    ) -> Task<Result<Option<ClipboardItem>, ClipboardReadError>> {
        let (tx, mut rx) = oneshot::channel();
        let started = {
            let mut under_way = self.under_way.lock();
            match under_way.as_ref().filter(|r| r.stamp == stamp) {
                Some(same) => {
                    same.waiting.lock().callers.push(tx);
                    None
                }
                None => {
                    let waiting = Arc::new(Mutex::new(Waiting {
                        callers: vec![tx],
                        then: vec![],
                    }));
                    *under_way = Some(UnderWay {
                        stamp,
                        waiting: waiting.clone(),
                    });
                    Some(waiting)
                }
            }
        };
        if let Some(waiting) = started {
            let mut finish = Finish {
                reads: self.clone(),
                waiting,
                contents: None,
            };
            let (done, answered) = mpsc::channel::<()>();
            let spawned = std::thread::Builder::new()
                .name("clipboard-read".into())
                .spawn(move || {
                    // One that panics is a paste of nothing, not a crash.
                    finish.contents = trek_caught::caught(read).ok();
                    drop(finish);
                    drop(done);
                });
            if let Err(error) = spawned {
                log::error!("couldn't start a thread to read the clipboard: {error}");
            }
            // Ends as `done` is dropped, however the read went.
            let _ = answered.recv_timeout(self.grace);
        }
        match rx.try_recv() {
            Ok(Some(contents)) => Task::ready(Ok(contents)),
            Ok(None) => {
                executor.spawn(async move { rx.await.map_err(|_| ClipboardReadError::Unavailable) })
            }
            Err(oneshot::Canceled) => Task::ready(Err(ClipboardReadError::Unavailable)),
        }
    }
}

impl ClipboardReads {
    /// Do `work`, now or once the read under way has ended, on its thread. For a write on Windows,
    /// where the clipboard is closed to others while it's read.
    pub fn after(&self, work: impl FnOnce() + Send + 'static) {
        let under_way = self.under_way.lock();
        match under_way.as_ref() {
            Some(read) => read.waiting.lock().then.push(Box::new(work)),
            None => {
                drop(under_way);
                work();
            }
        }
    }
}

/// Ends a read as it's dropped: with its contents, or without if it panicked or never started.
struct Finish {
    reads: ClipboardReads,
    waiting: Arc<Mutex<Waiting>>,
    contents: Option<Contents>,
}

impl Drop for Finish {
    fn drop(&mut self) {
        self.reads
            .under_way
            .lock()
            .take_if(|r| Arc::ptr_eq(&r.waiting, &self.waiting));
        // Nothing joins from here on.
        let Waiting { callers, then } = std::mem::take(&mut *self.waiting.lock());
        if let Some(contents) = self.contents.take() {
            for caller in callers {
                let _ = caller.send(contents.clone());
            }
        }
        for work in then {
            work();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TestAppContext;

    fn text(words: &str) -> Option<ClipboardItem> {
        Some(ClipboardItem::new_string(words.into()))
    }

    /// With all the time a busy machine may need to run a thread.
    fn patient() -> ClipboardReads {
        ClipboardReads {
            grace: Duration::from_secs(60),
            ..Default::default()
        }
    }

    #[gpui::test]
    async fn a_clipboard_that_takes_long_doesnt_hold_the_caller(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let mut reads = ClipboardReads::default();
        let executor = cx.background_executor.clone();
        let (answer, asked) = mpsc::channel::<()>();
        // The read can't end before `answer`, so getting past these calls is the proof.
        let first = reads.read(1, &executor, move || {
            let _ = asked.recv();
            text("slow")
        });
        assert!(!first.is_ready());
        // Asked again meanwhile, it waits for the same read.
        let again = reads.read(1, &executor, || {
            panic!("a second read of the same contents")
        });
        assert!(!again.is_ready());
        // Something else copied meanwhile is read at once (a busy machine is given its time).
        reads.grace = Duration::from_secs(60);
        let newer = reads.read(2, &executor, || text("new"));
        assert!(newer.is_ready());
        assert_eq!(newer.await, Ok(text("new")));

        answer.send(()).unwrap();
        assert_eq!(first.await, Ok(text("slow")));
        assert_eq!(again.await, Ok(text("slow")));
    }

    #[gpui::test]
    async fn a_clipboard_that_answers_is_read_at_once(cx: &mut TestAppContext) {
        let reads = patient();
        for words in ["one", "two"] {
            let read = reads.read(1, &cx.background_executor, move || text(words));
            assert!(read.is_ready());
            assert_eq!(read.await, Ok(text(words)));
        }
    }

    #[gpui::test]
    async fn a_copy_during_a_slow_read_is_made_after_it(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let reads = ClipboardReads::default();
        let (answer, asked) = mpsc::channel::<()>();
        let slow = reads.read(1, &cx.background_executor, move || {
            let _ = asked.recv();
            text("slow")
        });
        let (copied, copies) = mpsc::channel();
        let copy = copied.clone();
        reads.after(move || copy.send("during").unwrap());
        assert!(copies.try_recv().is_err());
        answer.send(()).unwrap();
        assert_eq!(slow.await, Ok(text("slow")));
        assert_eq!(copies.recv(), Ok("during"));
        reads.after(move || copied.send("after").unwrap());
        assert_eq!(
            copies.try_recv(),
            Ok("after"),
            "at once, with none under way"
        );
    }

    /// A read of something newer takes the slow one's place, and what waited for that is still done.
    #[gpui::test]
    async fn a_newer_read_loses_no_copy(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let mut reads = ClipboardReads::default();
        let (answer, asked) = mpsc::channel::<()>();
        let slow = reads.read(1, &cx.background_executor, move || {
            let _ = asked.recv();
            text("slow")
        });
        let (copied, copies) = mpsc::channel();
        reads.after(move || copied.send("copied").unwrap());
        reads.grace = Duration::from_secs(60);
        let newer = reads.read(2, &cx.background_executor, || text("new"));
        assert_eq!(newer.await, Ok(text("new")));
        assert!(copies.try_recv().is_err());
        answer.send(()).unwrap();
        assert_eq!(slow.await, Ok(text("slow")));
        assert_eq!(copies.recv(), Ok("copied"));
    }

    #[gpui::test]
    async fn a_read_that_fails_leaves_the_next_one_to_work(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let reads = patient();
        let failed = reads.read(1, &cx.background_executor, || panic!("on purpose"));
        assert_eq!(failed.await, Err(ClipboardReadError::Unavailable));
        let next = reads.read(1, &cx.background_executor, || text("fine"));
        assert_eq!(next.await, Ok(text("fine")));
    }
}
