//! What makes a thread read from a phone or another computer say the same as it does here
//! (`trek_remote`'s `protocol/thread_truth.rs`): how a request was answered from there, where it
//! was asked; what a turn did to one of its files; and a call's output past its item's end.

use super::{clip_text_to, request_cards, resolved};
use crate::workspace::Workspace;
use gpui_kit::Context;
use std::time::Duration;
use trek_core::checkpoint::Repo;
use trek_core::store::{Item, ToolStatus};
use trek_core::transcript::Transcript;
use trek_remote as tr;

/// How many answered requests a thread remembers, newest last.
const TOLD_KEPT: usize = 32;
/// The most of what an answered request asked that's kept with it.
const TOLD_TEXT: usize = 16 << 10;
/// How long `turn_diff` waits for a turn still being counted.
const COUNT_WAIT: Duration = Duration::from_secs(10);

/// A request answered from a phone or another computer: its card as it closed, and the item it
/// was asked after. The transcript here has no row for it, so a device that reads the thread
/// afresh is told from this. Kept while Trek runs.
pub struct Told {
    pub rid: String,
    pub card: tr::ItemBody,
    after: String,
    /// Phones that followed the thread when it closed, or since, have been told of it.
    pub noted: bool,
}

impl Told {
    /// The index of the item it follows; `None` once that's gone (a rewind).
    pub fn at(&self, items: &Transcript) -> Option<usize> {
        items.position(&self.after)
    }
}

/// A tool row's status as the wire has it, and whether it was cut off: apps from before
/// `interrupted` show that as failed.
pub(super) fn status(s: ToolStatus) -> (tr::ToolStatus, bool) {
    match s {
        ToolStatus::Running => (tr::ToolStatus::Running, false),
        ToolStatus::Done => (tr::ToolStatus::Done, false),
        ToolStatus::Failed => (tr::ToolStatus::Failed, false),
        ToolStatus::Interrupted => (tr::ToolStatus::Failed, true),
        ToolStatus::Denied => (tr::ToolStatus::Denied, false),
    }
}

/// The end of a call's output, as its item carries it, and how long it all is when that's more.
pub(super) fn output(all: &str) -> (String, Option<u64>) {
    let end = tr::truncate_output(all);
    let cut = end.len() < all.len();
    (end.to_string(), cut.then_some(all.len() as u64))
}

/// Put `cards` among `items` (a transcript's or a page's, in order), each before the first item
/// that comes after the one it follows.
pub(super) fn place(items: &mut Vec<tr::Item>, cards: Vec<(usize, tr::Item)>) {
    // `i12`, and `c12` after it.
    let index = |i: &tr::Item| match i.id.split_at_checked(1) {
        Some(("i" | "c", n)) => n.parse::<usize>().ok(),
        _ => None,
    };
    for (after, card) in cards {
        let at = items
            .iter()
            .position(|i| index(i).is_some_and(|ix| ix > after) || i.body.is_open_request())
            .unwrap_or(items.len());
        items.insert(at, card);
    }
}

impl Workspace {
    /// The card `req` answers, closed as it says, to be kept if the answer is taken (`keep_told`).
    /// `None` for what no device is shown a card of (a secret, a server's question).
    pub(super) fn told_card(&self, req: &tr::AnswerRequest) -> Option<Told> {
        if matches!(
            req.response,
            tr::AnswerResponse::Secret { .. } | tr::AnswerResponse::Server { .. }
        ) {
            return None;
        }
        let live = self.live.get(&req.thread_id)?;
        // A thought with nothing in it doesn't stay in the transcript.
        let after = live
            .items
            .iter()
            .rposition(|i| !matches!(i, Item::Reasoning { text } if text.trim().is_empty()))?;
        let (rid, card) = request_cards(self, &req.thread_id)
            .into_iter()
            .find(|(rid, _)| *rid == req.request_id)?;
        let mut card = resolved(card, Some(req.response.clone()));
        if let tr::ItemBody::Approval { detail: text, .. }
        | tr::ItemBody::Plan { markdown: text, .. } = &mut card
        {
            *text = clip_text_to(text, TOLD_TEXT);
        }
        Some(Told {
            rid,
            card,
            after: live.items.id_at(after)?.to_string(),
            noted: false,
        })
    }

    pub(super) fn keep_told(&mut self, id: &str, told: Told) {
        let Some(remote) = self.remote.as_mut() else {
            return;
        };
        let kept = remote.told.entry(id.to_string()).or_default();
        kept.retain(|t| t.rid != told.rid);
        kept.push(told);
        let over = kept.len().saturating_sub(TOLD_KEPT);
        kept.drain(..over);
    }

    /// The requests of `id` answered from a device, each with the index of the item it follows,
    /// for those in `within`.
    pub(super) fn told_in(
        &self,
        id: &str,
        within: std::ops::Range<usize>,
    ) -> Vec<(usize, String, tr::ItemBody)> {
        let (Some(remote), Some(live)) = (self.remote.as_ref(), self.live.get(id)) else {
            return vec![];
        };
        remote
            .told
            .get(id)
            .into_iter()
            .flatten()
            .filter_map(|t| {
                let at = t.at(&live.items).filter(|at| within.contains(at))?;
                Some((at, t.rid.clone(), t.card.clone()))
            })
            .collect()
    }

    /// `turn_diff`: what the turn whose `changes` item is `req.item_id` did to `req.path`, one of
    /// the files counted for it, between the snapshots it was counted from.
    pub(super) fn remote_turn_diff(
        &mut self,
        req: tr::TurnDiffRequest,
        reply: tr::Reply<tr::GitDiff>,
        cx: &mut Context<Self>,
    ) {
        let id = req.thread_id.clone();
        let (counted, wait) = tokio::sync::oneshot::channel();
        // Read in first: a thread nobody opened here yet has no turns to look for.
        self.when_loaded(id.clone(), counted, cx, move |ws, cx| {
            let gone = || tr::HostError::not_found("No such turn");
            let end = req.item_id.strip_prefix('c').and_then(|n| n.parse().ok());
            let end: usize = end.ok_or_else(gone)?;
            let live = ws.live.get(&req.thread_id).ok_or_else(gone)?;
            if !matches!(live.items.get(end), Some(Item::TurnEnd { .. })) {
                return Err(gone());
            }
            let item = live.items.id_at(end).ok_or_else(gone)?.to_string();
            ws.load_turn_changes(&req.thread_id, end, cx);
            Ok((item, req.path))
        });
        cx.spawn(async move |this, cx| {
            let answer = async {
                let closing = || tr::HostError::other("Trek is closing");
                let (item, path) = wait.await.map_err(|_| closing())??;
                let step = Duration::from_millis(50);
                let mut waited = Duration::ZERO;
                let (range, changes) = loop {
                    let found = this
                        .update(cx, |ws, cx| {
                            let end = ws.live.get(&id)?.items.position(&item)?;
                            ws.load_turn_changes(&id, end, cx);
                            Some((ws.turn_range(&id, &item), ws.turn_changes_counting(&id, &item)))
                        })
                        .map_err(|_| closing())?
                        .ok_or_else(|| tr::HostError::not_found("No such turn"))?;
                    match found {
                        (Some(found), _) => break found,
                        (None, true) if waited < COUNT_WAIT => {
                            cx.background_executor().timer(step).await;
                            waited += step;
                        }
                        (None, true) => {
                            return Err(tr::HostError::other(
                                "Trek is still counting what this turn changed. Try again in a moment.",
                            ));
                        }
                        (None, false) => {
                            return Err(tr::HostError::not_found(
                                "Trek has no snapshot of this turn, so there's no diff of it.",
                            ));
                        }
                    }
                };
                // Only what the turn's own list names: a device reads changes, not the disk.
                let file = (changes.files.iter().find(|f| f.path == path)).ok_or_else(|| {
                    tr::HostError::not_found(format!("This turn didn't change {path}"))
                })?;
                let old = match &file.status {
                    trek_core::changes::FileStatus::Renamed { from } => Some(from.clone()),
                    _ => None,
                };
                let named = path.clone();
                let patch = cx
                    .background_executor()
                    .spawn(async move {
                        Repo::find(&range.repo)
                            .ok_or_else(|| anyhow::anyhow!("The repository is gone"))
                            .and_then(|r| {
                                r.diff_patch(&range.from, &range.to, &path, old.as_deref())
                            })
                    })
                    .await
                    .map_err(|e| {
                        tracing::warn!("a turn's diff for a device: {e:#}");
                        tr::HostError::other("Trek couldn't read this turn's snapshot from git.")
                    })?;
                let (diff, truncated) = super::git::capped(patch);
                Ok(tr::GitDiff {
                    path: named,
                    diff,
                    truncated,
                })
            }
            .await;
            let _ = reply.send(answer);
        })
        .detach();
    }

    /// `tool_output`: a call's output, all of it or its last `TOOL_OUTPUT_LIMIT` bytes.
    pub(super) fn remote_tool_output(
        &mut self,
        req: tr::ToolOutputRequest,
        reply: tr::Reply<tr::ToolOutput>,
        cx: &mut Context<Self>,
    ) {
        self.when_loaded(req.thread_id.clone(), reply, cx, move |ws, _| {
            let live = ws.live.get(&req.thread_id);
            let of = |items: &[Item]| {
                items.iter().rev().find_map(|i| match i {
                    Item::Tool { id, output, .. } if *id == req.call_id => Some(output.clone()),
                    _ => None,
                })
            };
            let all = live
                .and_then(|l| {
                    of(&l.items).or_else(|| l.sub_logs.values().find_map(|s| of(&s.items)))
                })
                .ok_or_else(|| tr::HostError::not_found("No such tool call"))?;
            Ok(tr::ToolOutput {
                output: tr::last_bytes(&all, tr::TOOL_OUTPUT_LIMIT).to_string(),
                total: all.len() as u64,
                thread_id: req.thread_id,
                call_id: req.call_id,
            })
        });
    }
}
