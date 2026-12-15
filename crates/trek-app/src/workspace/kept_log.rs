//! The two logs Trek keeps of what agents did (with secrets and money, `secrets::audit`; between
//! the staff's bots, `staff::trail`) as the window shows them: read off its thread, since whether
//! a log is whole is asked of the Keychain, which can take seconds, and kept until a line is added.

use super::Workspace;
use gpui_kit::{AppContext as _, Context};
use std::sync::Arc;
use trek_core::secrets::audit::{self, Integrity};
use trek_core::staff::trail;

/// Its newest lines, newest first, and whether it's as Trek left it.
pub type Log<E> = Arc<(Vec<E>, Integrity)>;

pub(super) struct KeptLog<E> {
    /// As last read, and how many lines had been added when that began.
    read: Option<(u64, Log<E>)>,
    reading: bool,
    /// Something else may have changed the file.
    doubtful: bool,
}

impl<E> Default for KeptLog<E> {
    fn default() -> Self {
        Self {
            read: None,
            reading: false,
            doubtful: false,
        }
    }
}

impl<E> KeptLog<E> {
    /// Whether to read it now, `added` lines into Trek's run; from then on it's being read.
    fn due(&mut self, added: u64) -> bool {
        let old = self.doubtful || self.read.as_ref().is_none_or(|(then, _)| *then != added);
        if !old || self.reading {
            return false;
        }
        (self.reading, self.doubtful) = (true, false);
        true
    }

    fn came(&mut self, added: u64, log: (Vec<E>, Integrity)) {
        self.reading = false;
        self.read = Some((added, Arc::new(log)));
    }

    fn last(&self) -> Option<Log<E>> {
        self.read.as_ref().map(|(_, log)| log.clone())
    }
}

impl Workspace {
    /// What agents did with the user's secrets and money, as last read. `None`: not read yet; the
    /// workspace notifies when it is, and when a line added since is in it.
    pub fn activity(&mut self, cx: &mut Context<Self>) -> Option<Log<audit::Event>> {
        let added = audit::revision();
        if self.activity.due(added) {
            let read = cx.background_spawn(async { audit::read(audit::MAX_READ) });
            cx.spawn(async move |this, cx| {
                let log = read.await;
                let _ = this.update(cx, |ws, cx| {
                    ws.activity.came(added, log);
                    cx.notify();
                });
            })
            .detach();
        }
        self.activity.last()
    }

    /// The staff's trail, as [`Self::activity`] is.
    pub fn staff_trail(&mut self, cx: &mut Context<Self>) -> Option<Log<trail::Entry>> {
        let added = trail::revision();
        if self.bots.staff.trail.due(added) {
            let read = cx.background_spawn(async { trail::read(trail::MAX_READ) });
            cx.spawn(async move |this, cx| {
                let log = read.await;
                let _ = this.update(cx, |ws, cx| {
                    ws.bots.staff.trail.came(added, log);
                    cx.notify();
                });
            })
            .detach();
        }
        self.bots.staff.trail.last()
    }

    /// A page that shows one of them opens: it's read again, as something else may have changed
    /// the file since.
    pub fn logs_doubtful(&mut self) {
        self.activity.doubtful = true;
        self.bots.staff.trail.doubtful = true;
    }
}
