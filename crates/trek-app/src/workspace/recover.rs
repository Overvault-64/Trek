//! Turns that failed for a reason that passes are taken up again by Trek itself
//! (`trek_core::recover`), so a turn only counts as failed once that gives up:
//!
//! - The network: the thread pauses as at a usage limit, but offline (`Pause::offline`). Trek
//!   tries again after growing waits (15 s up to 5 min): a look at the connection and, if it's
//!   there, "Continue where you left off." (or what the user queued meanwhile). It also looks
//!   every few seconds for the connection coming back, and goes at once when it does. Two hours
//!   of waits without getting through, and it gives up: the turn fails as it would have. A step
//!   finished ends the outage, so the next one starts afresh.
//! - The agent's process crashed (or never answered as it started): restarted once, its session
//!   resumed, and told to continue.
//! - The answer ran into the output limit: told to continue, once.
//!
//! Not for a side chat, a thread on another machine, a Google agent on a personal plan (only
//! the user may drive one), or a turn of Muse's that failed as Muse was turned off.

use super::{Workspace, WorkspaceEvent, follow_ups};
use gpui_kit::{Context, Task};
use std::rc::Rc;
use std::time::Duration;
use trek_core::limit::{CONTINUE, Pause};
use trek_core::recover::{self, Failure};
use trek_core::store::Item;
use trek_core::{AgentId, RunState};

/// Says whether an agent's provider can be reached now. Trek's own look (`recover::online`)
/// when unset; tests answer for themselves.
pub type OnlineProbe = Rc<dyn Fn(&AgentId) -> async_channel::Receiver<bool>>;

/// How often Trek looks for the connection coming back while a thread waits for it, between its
/// tries.
const NETWORK_WATCH: Duration = Duration::from_secs(15);

/// What the thread says when the user stops the wait.
const STOPPED_WAITING: &str = "Stopped waiting for the connection. Send a message to carry on.";

/// Recovery under way for a thread's turn: kept until a turn ends without failing.
#[derive(Debug, Clone, Default)]
pub struct Recovery {
    /// When the network first failed the turn (unix ms): an outage is on.
    since: Option<i64>,
    /// Tries in this outage that failed.
    tries: u32,
    /// The agent was restarted after it crashed.
    restarted: bool,
    /// The agent was told to go on past its output limit.
    continued: bool,
}

impl Recovery {
    /// The agent finished a step, so it's getting through: the outage is over, and a later one
    /// starts with short waits and the full two hours.
    pub(super) fn reached(&mut self) {
        self.since = None;
        self.tries = 0;
    }
}

/// What Trek does about a failed turn.
#[derive(Debug, Clone, PartialEq)]
pub enum Plan {
    /// Wait for the connection, then resend: first looked at `next`.
    Offline {
        error: String,
        since: i64,
        tries: u32,
        next: i64,
    },
    /// The agent crashed: start it again on its session, and continue.
    Restart { error: String },
    /// The answer hit the output limit: continue.
    Continue { error: String },
}

impl Plan {
    /// What goes to the agent at once: "continue", for a restart or past the output limit.
    pub fn resend(&self) -> Option<String> {
        match self {
            Plan::Offline { .. } => None,
            Plan::Restart { .. } | Plan::Continue { .. } => Some(CONTINUE.to_string()),
        }
    }
}

/// The last error the transcript's latest turn shows, or its last notice ("Interrupted"):
/// what the turn ended on.
pub(super) fn turn_end_reason(items: &[Item]) -> Option<String> {
    let mut notice = None;
    for i in items.iter().rev() {
        match i {
            Item::User { aside: false, .. } => break,
            Item::Error { text } => return Some(text.clone()),
            Item::Notice { text } if notice.is_none() => notice = Some(text.clone()),
            _ => {}
        }
    }
    notice
}

impl Workspace {
    /// `id`'s turn just failed (`exited`: its session ended with it). What Trek will do about
    /// it, if anything; the transcript's error says so. With nothing to do (not a passing
    /// failure, or recovery gave up), the error is made plain where it hides the fix, and the
    /// turn fails.
    pub(super) fn recovery_plan(&mut self, id: &str, exited: bool) -> Option<Plan> {
        let eligible = !crate::machines::is_remote(id)
            && self.thread(id).is_some_and(|t| t.side_of.is_none())
            && !self.held_from_schedules(id)
            && (self.live.get(id)).is_none_or(|l| l.muse_stopped.is_none());
        let now = self.now();
        let agent = self
            .thread(id)
            .map(|t| t.agent.display_name())
            .unwrap_or_default();
        let live = self.live.get_mut(id)?;
        let error = turn_end_reason(&live.items)?;
        let class = recover::classify(&error);
        let rec = live.recovery.get_or_insert_with(Recovery::default);
        let plan = match class {
            _ if !eligible => None,
            Failure::Network => {
                let tries = if rec.since.is_some() {
                    rec.tries + 1
                } else {
                    0
                };
                let since = *rec.since.get_or_insert(now);
                rec.tries = tries;
                recover::next_try(now, tries).map(|next| Plan::Offline {
                    error: error.clone(),
                    since,
                    tries,
                    next,
                })
            }
            Failure::Crash if exited && !rec.restarted => {
                rec.restarted = true;
                Some(Plan::Restart {
                    error: error.clone(),
                })
            }
            Failure::OutputLimit if !rec.continued => {
                rec.continued = true;
                Some(Plan::Continue {
                    error: error.clone(),
                })
            }
            _ => None,
        };
        // Said in place of the error: what Trek is doing about it. Given up, or nothing to do,
        // the error stays, said so the user knows what to fix.
        let text = match &plan {
            Some(Plan::Offline { .. }) => Some(recover::offline_note(&error)),
            Some(Plan::Restart { .. }) => Some(format!(
                "{} · Trek restarted {agent} to carry on.",
                error.trim().trim_end_matches('.')
            )),
            Some(Plan::Continue { .. }) => Some(format!(
                "{} · Trek asked it to carry on.",
                error.trim().trim_end_matches('.')
            )),
            None => None,
        };
        let fixed = match (&plan, class) {
            (None, Failure::Network) if eligible => recover::gave_up(&error),
            (None, _) => recover::plain(&error),
            _ => error.clone(),
        };
        if plan.is_none() {
            live.recovery = None;
        }
        // A resend that failed again says nothing new: its bar counts the tries.
        if let Some(Plan::Offline { tries: 1.., .. }) = &plan
            && let Some(pos) = live
                .items
                .iter()
                .rposition(|i| matches!(i, Item::Error { text } if *text == error))
        {
            let mut ix = 0;
            live.items.retain(|_| {
                ix += 1;
                ix - 1 != pos
            });
            live.revision += 1;
            return plan;
        }
        let replacement = match text {
            Some(note) => Some(Item::Notice { text: note }),
            None if fixed != error => Some(Item::Error { text: fixed }),
            None => None,
        };
        if let Some(new) = replacement
            && let Some(i) = live
                .items
                .rfind_mut(|i| matches!(i, Item::Error { text } if *text == error))
        {
            *i = new;
        }
        live.revision += 1;
        plan
    }

    /// A turn of `id`'s ended without failing (or the user stopped it): what recovery there
    /// was is over.
    pub(super) fn recovery_over(&mut self, id: &str) {
        if let Some(l) = self.live.get_mut(id) {
            l.recovery = None;
        }
    }

    /// The network failed `id`'s turn: the thread pauses until the connection is back. What
    /// was queued behind the turn waits with it. What a resend had sent isn't sent again: the
    /// agent's session has it, and "continue" goes on from there.
    pub(super) fn pause_offline(&mut self, id: &str, plan: Plan, cx: &mut Context<Self>) {
        let Plan::Offline {
            error,
            since,
            tries,
            next,
        } = plan
        else {
            return;
        };
        let queued = match self.live.get_mut(id) {
            Some(l) => {
                l.resuming = None;
                follow_ups::take_to_wait(l)
            }
            None => vec![],
        };
        let mut pause = Pause::offline(error, since, next, tries);
        if let Some(old) = self.pause(id) {
            pause.queued = old.queued.clone();
        }
        pause.queued.extend(queued);
        // A look from an earlier wait says nothing about this one.
        self.network_down.remove(id);
        self.mutate_thread(id, cx, |t| {
            t.paused = Some(pause);
            t.run_state = RunState::Idle;
        });
        self.keep_agents_queue();
        if let Some(l) = self.live.get_mut(id) {
            l.revision += 1;
        }
        self.schedule_limits(cx);
    }

    /// Whether `agent`'s provider can be reached, as the answer comes in.
    fn look_online(&self, agent: &AgentId) -> async_channel::Receiver<bool> {
        match &self.online_probe {
            Some(probe) => probe(agent),
            None => {
                let (tx, rx) = async_channel::bounded(1);
                let agent = agent.clone();
                trek_core::runtime().spawn(async move {
                    let _ = tx.send(recover::online(&agent).await).await;
                });
                rx
            }
        }
    }

    /// `id`'s offline pause is due: look at the connection. Back, the turn goes again; still
    /// down, that was a try, and the next is later, until recovery gives up.
    pub(super) fn retry_when_online(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(agent) = self.thread(id).map(|t| t.agent.clone()) else {
            return;
        };
        if !self.limit_checks.insert(id.to_string()) {
            return;
        }
        let rx = self.look_online(&agent);
        let asked = self.wait_key(id);
        let id = id.to_string();
        let task: Task<()> = cx.spawn(async move |this, cx| {
            let up = rx.recv().await.unwrap_or(false);
            let _ = this.update(cx, |this, cx| {
                this.limit_checks.remove(&id);
                if this.staff_holds_back(&id, cx) {
                    this.schedule_limits(cx);
                    return;
                }
                // Called off, or carried on by hand, meanwhile: what this look found says
                // nothing about a wait that came after the one it was for.
                let same = this.wait_key(&id) == asked;
                let Some(pause) = this
                    .pause(&id)
                    .filter(|p| same && p.offline && p.resume)
                    .cloned()
                else {
                    this.schedule_limits(cx);
                    return;
                };
                if up {
                    this.resend(&id, pause, cx);
                } else {
                    this.network_down.insert(id.clone());
                    let tries = pause.tries + 1;
                    match recover::next_try(this.now(), tries) {
                        Some(at) => this.update_pause(&id, cx, |p| {
                            p.tries = tries;
                            p.resets_at = Some(at);
                        }),
                        None => this.give_up_offline(&id, cx),
                    }
                }
                this.schedule_limits(cx);
            });
        });
        self.keep(task);
    }

    /// Which wait for the connection `id` is in, to tell it from a later one: when its outage
    /// began, the tries so far and when the next is due.
    fn wait_key(&self, id: &str) -> Option<(i64, u32, Option<i64>)> {
        self.pause(id)
            .filter(|p| p.offline)
            .map(|p| (p.since, p.tries, p.resets_at))
    }

    /// The threads waiting for the connection, each with its agent.
    fn waiting_offline(&self) -> Vec<(String, AgentId)> {
        self.threads
            .iter()
            .filter(|t| t.paused.as_ref().is_some_and(|p| p.offline && p.resume))
            .map(|t| (t.id.clone(), t.agent.clone()))
            .collect()
    }

    /// While a thread waits for the connection, look for it coming back between its tries: a
    /// look that finds it, after one that didn't, goes at once.
    pub(super) fn watch_network(&mut self, cx: &mut Context<Self>) {
        if self.network_watch.is_some() || self.waiting_offline().is_empty() {
            return;
        }
        self.network_watch = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(NETWORK_WATCH).await;
                // One look for each agent, however many of its threads wait.
                let Ok((asked, looks)) = this.update(cx, |this, _| {
                    let mut asked = Vec::new();
                    let mut looks: Vec<(AgentId, async_channel::Receiver<bool>)> = vec![];
                    for (id, agent) in this.waiting_offline() {
                        asked.push((this.wait_key(&id), id));
                        if !looks.iter().any(|(a, _)| *a == agent) {
                            let rx = this.look_online(&agent);
                            looks.push((agent, rx));
                        }
                    }
                    (asked, looks)
                }) else {
                    return;
                };
                let mut found = Vec::new();
                for (agent, rx) in looks {
                    found.push((agent, rx.recv().await.unwrap_or(false)));
                }
                let watching = this.update(cx, |this, cx| {
                    for (id, agent) in this.waiting_offline() {
                        // A wait that began while the look was out waits for the next one.
                        let key = this.wait_key(&id);
                        if !asked.iter().any(|(k, i)| *i == id && *k == key) {
                            continue;
                        }
                        match found.iter().find(|(a, _)| *a == agent) {
                            Some((_, false)) => {
                                this.network_down.insert(id);
                            }
                            // Back: unless a try is looking at it this moment.
                            Some((_, true))
                                if !this.limit_checks.contains(&id)
                                    && this.network_down.remove(&id)
                                    && !this.staff_holds_back(&id, cx) =>
                            {
                                this.retry_offline_now(&id, cx);
                            }
                            _ => {}
                        }
                    }
                    let watching = !this.waiting_offline().is_empty();
                    if !watching {
                        this.network_watch = None;
                        this.network_down.clear();
                    }
                    watching
                });
                if !watching.unwrap_or(false) {
                    return;
                }
            }
        }));
    }

    /// "Try now" on an offline pause: the turn goes again at once, connection or not.
    pub fn retry_offline_now(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(pause) = self.pause(id).filter(|p| p.offline).cloned() {
            self.resend(id, pause, cx);
            self.schedule_limits(cx);
        }
    }

    /// The user's Stop on a thread that waits for the connection: Trek doesn't try again. What
    /// was queued goes back to the composer.
    pub(super) fn stop_waiting(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self.pause(id).is_some_and(|p| p.offline) {
            return;
        }
        self.ensure_loaded(id, cx);
        self.end_pause(id, false, cx);
        self.network_down.remove(id);
        if let Some(l) = self.live.get_mut(id) {
            l.items.push(Item::Notice {
                text: STOPPED_WAITING.into(),
            });
            l.revision += 1;
        }
        self.persist_items(id, cx);
        // A sub-agent's parent hears it was stopped.
        self.task_turn_ended(id, true, cx);
    }

    /// The connection is back: send what waited for it (or "continue"), keeping count of the
    /// tries, so one that fails again pauses again and waits longer.
    fn resend(&mut self, id: &str, pause: Pause, cx: &mut Context<Self>) {
        self.mutate_thread(id, cx, |t| t.paused = None);
        self.network_down.remove(id);
        self.ensure_loaded(id, cx);
        let mut messages = pause.messages().into_iter();
        let Some(first) = messages.next() else { return };
        let running = self.turn_running(id);
        let live = self.live.entry(id.to_string()).or_default();
        let rec = live.recovery.get_or_insert_with(Recovery::default);
        rec.since = Some(pause.since);
        rec.tries = pause.tries;
        if running {
            live.queued.insert(0, first);
        } else {
            self.deliver(id, first, None, true, cx);
        }
        (self.live.entry(id.to_string()).or_default().queued).extend(messages);
        self.keep_agents_queue();
        self.queue_changed(id, cx);
    }

    /// Recovery gave up on `id`: two hours of waits without the connection. The turn failed
    /// after all: it says so, its stop is recorded as failed, and the user hears it as any failure.
    fn give_up_offline(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(pause) = self.pause(id).cloned() else {
            return;
        };
        let text = recover::gave_up(&pause.message);
        self.mutate_thread(id, cx, |t| {
            t.paused = None;
            t.run_state = RunState::Failed;
        });
        if let Some(l) = self.live.get_mut(id) {
            l.recovery = None;
            l.items.push(Item::Error { text: text.clone() });
            l.revision += 1;
        }
        if let Err(e) = self.store.fail_last_stop(id, &text) {
            tracing::warn!("record failed turn of {id}: {e:#}");
        }
        crate::privacy::count_action("turn-failed");
        self.hand_back(id, pause.queued, cx);
        self.persist_items(id, cx);
        // A sub-agent's parent hears it failed; the user hears of their own threads.
        self.task_turn_ended(id, false, cx);
        if let Some(t) = self.thread(id).filter(|t| t.parent_id.is_none()).cloned() {
            cx.emit(WorkspaceEvent::Attention {
                message: format!("Failed: {}", t.title),
                thread: id.to_string(),
                button: None,
            });
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turn_ends_on_its_last_error_or_notice() {
        let user = |text: &str| Item::User {
            text: text.into(),
            images: vec![],
            at: None,
            resume: None,
            aside: false,
        };
        let items = vec![
            user("first"),
            Item::Error { text: "old".into() },
            user("second"),
            Item::Notice {
                text: "Interrupted".into(),
            },
        ];
        assert_eq!(turn_end_reason(&items).as_deref(), Some("Interrupted"));
        let items = vec![
            user("go"),
            Item::Error {
                text: "ECONNRESET".into(),
            },
            Item::Notice {
                text: "later note".into(),
            },
        ];
        assert_eq!(turn_end_reason(&items).as_deref(), Some("ECONNRESET"));
        assert_eq!(turn_end_reason(&[user("clean")]), None);
        assert_eq!(
            Plan::Continue { error: "x".into() }.resend().as_deref(),
            Some(CONTINUE)
        );
    }
}
