//! Once, on the first launch of a Trek that keeps them apart: what other threads' agents had sent
//! and Trek had left in message boxes as if the user had typed it (`trek_core::sent_drafts`)
//! comes out of them. In a thread that still has work to go on with it's queued under its
//! sender, as it would be today; in one that's finished it goes.
//!
//! The sender's records are read away from the window, and only for a draft in a thread an agent
//! started. A message box opened meanwhile waits for its draft until they are.

use super::lineage::ThreadState;
use super::unsent::Sorting;
use super::{Workspace, WorkspaceEvent};
use gpui_kit::Context;
use trek_core::queue::{Queued, Sender};
use trek_core::store::Store;
use trek_core::{AgentId, sent_drafts};

/// The store's note that it's done (`Store::done_once`).
const DONE: &str = "agents' old drafts sorted";

/// A draft to look at: its key, its thread, the thread whose agent started that, and its words.
struct Due {
    key: String,
    thread: String,
    starter: String,
    text: String,
}

/// What's an agent's in a draft, and what's left of it.
struct Sorted {
    due: Due,
    theirs: Vec<String>,
    left: String,
}

fn sort(store: &Store, due: Due) -> Sorted {
    let rows =
        (store.tool_details(&due.starter, sent_drafts::TOOL, &due.thread)).unwrap_or_default();
    // The calls in full, when a row doesn't have one whole.
    let calls = match rows.iter().any(|r| r.ends_with('…')) {
        true => (store.thread(&due.starter).ok().flatten())
            .filter(|t| t.agent == AgentId::ClaudeCode)
            .and_then(|t| t.native_id)
            .map(|s| trek_core::import::claude::calls_of(&s, sent_drafts::TOOL, &due.thread))
            .unwrap_or_default(),
        false => vec![],
    };
    let sent = sent_drafts::messages(&due.thread, &rows, &calls);
    let (theirs, left) = sent_drafts::take_out(&due.text, &sent);
    Sorted { due, theirs, left }
}

impl Workspace {
    pub(super) fn sort_old_drafts(&mut self, cx: &mut Context<Self>) {
        if self.store.done_once(DONE).unwrap_or(true) {
            return;
        }
        let due: Vec<Due> = (self.unsent.kept_for_threads())
            .filter_map(|(key, thread, text)| {
                let starter = self.thread(thread)?.started_by.clone()?;
                (!text.trim().is_empty()).then(|| Due {
                    key: key.to_string(),
                    thread: thread.to_string(),
                    starter,
                    text: text.to_string(),
                })
            })
            .collect();
        if due.is_empty() {
            return self.old_drafts_sorted();
        }
        self.unsent.sorting = due
            .iter()
            .map(|d| (d.key.clone(), Sorting::Unasked))
            .collect();
        let store = self.store.clone();
        let work = (cx.background_executor())
            .spawn(async move { due.into_iter().map(|d| sort(&store, d)).collect::<Vec<_>>() });
        let task = cx.spawn(async move |this, cx| {
            let sorted = work.await;
            let _ = this.update(cx, |this, cx| {
                for s in sorted {
                    this.old_draft_sorted(s, cx);
                }
                // Not saved, the drafts are there as they were: looked through again next time.
                if this.keep_agents_queue() {
                    this.old_drafts_sorted();
                }
                cx.notify();
            });
        });
        self.keep(task);
    }

    fn old_drafts_sorted(&self) {
        if let Err(e) = self.store.note_once(DONE) {
            tracing::warn!("note that old drafts were sorted: {e:#}");
        }
    }

    fn old_draft_sorted(&mut self, s: Sorted, cx: &mut Context<Self>) {
        let Sorted { due, theirs, left } = s;
        if !theirs.is_empty() {
            tracing::info!("{}: {} of its draft was agents'", due.thread, theirs.len());
            self.unsent.reword(&due.key, &due.text, &left);
            let finished = self.thread_state(&due.thread) == ThreadState::Finished
                && (self.interrupted_offer(&due.thread)).is_none_or(|o| !o.open());
            if !finished {
                let from = Sender {
                    thread: due.starter.clone(),
                    name: (self.store.thread(&due.starter).ok().flatten())
                        .map(|t| t.title)
                        .unwrap_or_default(),
                };
                let queued = theirs.into_iter().map(|t| Queued::sent_by(from.clone(), t));
                let live = self.live.entry(due.thread.clone()).or_default();
                live.queued.extend(queued);
                live.left_behind = true;
                self.queue_changed(&due.thread, cx);
            }
        }
        // A message box is waiting for it.
        if self.unsent.sorting.remove(&due.key) == Some(Sorting::Asked)
            && self.on_screen(&due.thread)
            && let Some((text, images)) = self.unsent.take(&due.key)
        {
            cx.emit(WorkspaceEvent::RestoreQueued {
                thread: due.thread,
                text,
                images,
            });
        }
    }
}
