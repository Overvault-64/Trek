//! Threads an agent starts as the user's own (`start_thread`), and the thread its work moves to
//! when its context runs out (`handoff`). Unlike a sub-agent (`orchestrate`), such a thread is in
//! the sidebar like one the user started: it remembers the thread that started it
//! (`Thread::started_by`) or that it continues (`Thread::continued_from`), and both transcripts
//! carry a row linking the two (`trek_core::lineage`).
//!
//! The agent that started a thread can follow it (`list_threads`, `thread_status`, `read_thread`)
//! and message it (`send_to_thread`); no other thread of the user's answers to it. A started
//! thread runs with its starter's access level at most, and chains of them are capped
//! (`lineage::MAX_DEPTH`, `MAX_RUNNING`, `MAX_PER_REQUEST`, `MAX_HANDOFFS_IN_A_ROW`).

mod from_machines;
mod on_machines;

pub(crate) use from_machines::{MachineStart, sent_from_another_computer};

use super::follow_ups::When;
use super::orchestrate::TaskState;
use super::{Prefs, Route, UndoAction, Workspace, WorkspaceEvent};
use crate::ipc::{Call, Reply};
use gpui_kit::Context;
use serde_json::{Value, json};
use std::collections::HashSet;
use trek_core::google::{self, Driver};
use trek_core::lineage::{
    self, Link, MAX_DEPTH, MAX_HANDOFFS_IN_A_ROW, MAX_PER_REQUEST, MAX_RUNNING,
};
use trek_core::orchestrate::{self as orch, Outcome, Report};
use trek_core::queue::{Queued, Sender};
use trek_core::store::{Item, Thread, now_ms};
use trek_core::{RunState, ThreadSource};
use trek_i18n::t;

/// Whether an agent started `t` (`start_thread`), or it took over another thread's work (`handoff`).
pub fn agent_started(t: &Thread) -> bool {
    t.started_by.is_some() || t.continued_from.is_some()
}

/// Where a thread an agent started stands, as its tools and its row say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThreadState {
    Working,
    /// Waiting on the user: an approval, a question or a plan.
    NeedsApproval,
    /// Stopped at a usage limit until it resets.
    Paused,
    Finished,
    Failed,
}

/// Said of a thread whose worktree's folder is gone: it can't take a turn until the user brings
/// the folder back, or runs it in the project's folder, from the thread itself.
const WORKTREE_GONE: &str = "Its worktree folder is gone (removed, as after its branch merged), so it can't run again until the user restores it from the thread.";

/// Which threads `list_threads` was asked for.
#[derive(Clone, Copy)]
enum Listed {
    All,
    In(ThreadState),
}

impl ThreadState {
    pub fn key(self) -> &'static str {
        match self {
            ThreadState::Working => "working",
            ThreadState::NeedsApproval => "waiting_for_approval",
            ThreadState::Paused => "paused",
            ThreadState::Finished => "finished",
            ThreadState::Failed => "failed",
        }
    }

    pub fn label(self) -> String {
        match self {
            ThreadState::Working => t!("mark-working"),
            ThreadState::NeedsApproval => t!("task-needs-you"),
            ThreadState::Paused => t!("thread-paused-at-limit"),
            ThreadState::Finished => t!("thread-finished"),
            ThreadState::Failed => t!("mark-failed"),
        }
    }
}

impl Workspace {
    /// One of the lineage tools, called by `caller`'s agent. `None`: the call waits on a thread
    /// (`read_thread` with `wait`), and its answer comes when that's done.
    pub(super) fn handle_thread_call(
        &mut self,
        call: &Call,
        cx: &mut Context<Self>,
    ) -> Option<Result<Value, String>> {
        let caller = call.thread.as_str();
        let text = |k: &str| {
            call.params
                .get(k)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
        };
        let id = text("id").unwrap_or_default().to_string();
        let remote = crate::machines::is_remote(&id);
        Some(match call.method.as_str() {
            // On another computer paired with Trek: its answer comes once the machine's does.
            "start_thread" if text("machine").is_some() => {
                let machine = text("machine").unwrap_or_default();
                return self.start_on_machine_for(call, machine, cx);
            }
            "start_thread" => self.start_agent_thread(caller, &call.params, cx).map(|id| {
                let mut v = self.thread_json(&id, false);
                v["note"] = json!("It's in the user's sidebar and runs on its own. Follow it with thread_status or read_thread (wait true to wait for it); send it more with send_to_thread.");
                v
            }),
            "handoff" => self.handoff(caller, &call.params, cx).map(|id| {
                let mut v = self.thread_json(&id, false);
                v["note"] = json!("Handed off: the new thread has your brief and carries the work on. End your turn now, without doing more here.");
                v
            }),
            "list_threads" => self.list_threads(caller, &call.params),
            "thread_status" if remote => return self.machine_read(call, &id, false, cx),
            "thread_status" => self.thread_status(caller, &id),
            "read_thread" => {
                let wait = call.params.get("wait").and_then(Value::as_bool) == Some(true);
                // Not on a machine that can't be reached: it's answered with how it was last heard of.
                let reachable = !remote || self.machines.reachable_row(&id).is_some();
                if wait
                    && reachable
                    && self.follows(caller, &id).is_ok()
                    && self.thread_state(&id) == ThreadState::Working
                {
                    // A machine's thread: its transcript comes along, for the answer at the end.
                    if remote {
                        self.follow_machine_thread_quietly(&id, cx);
                    }
                    let waiters = self.thread_waiters.entry(id.clone()).or_default();
                    // Calls given up on since (their connections closed) wait no more.
                    waiters.retain(|w| !w.is_closed());
                    waiters.push(call.reply.clone());
                    let wait = crate::ipc::wait_for(&call.params).min(self.longest_wait(caller));
                    let _ = call.reply.try_send(Reply::WaitingOnThread(id, wait));
                    return None;
                }
                if remote {
                    return self.machine_read(call, &id, true, cx);
                }
                let read = self.read_thread(caller, &id);
                // Read now, its news needn't wake the agent later.
                if read.is_ok() && self.thread_state(&id) != ThreadState::Working {
                    self.heard(caller, &id);
                }
                read
            }
            "send_to_thread" if remote => {
                return self.send_on_machine_for(call, &id, text("prompt"), text("when"), cx);
            }
            "send_to_thread" => {
                self.send_to_thread(caller, &id, text("prompt"), text("when"), cx)
            }
            other => Err(format!("Trek has no tool called {other}.")),
        })
    }

    /// `caller` as the sender of a message, by its title now.
    pub(super) fn sender(&self, caller: &str) -> Sender {
        Sender {
            thread: caller.to_string(),
            name: self
                .thread(caller)
                .map(|t| t.title.clone())
                .unwrap_or_default(),
        }
    }

    /// How many levels of agent-started threads (or sub-agents) `id` sits under.
    pub fn lineage_depth(&self, id: &str) -> usize {
        let up = |t: &str| {
            let t = self
                .thread(t)
                .cloned()
                .or_else(|| self.store.thread(t).ok().flatten())?;
            t.started_by.or(t.parent_id)
        };
        let here = lineage::depth(id, &up);
        let from_machines = &self.machines.agents.from_machines;
        if from_machines.is_empty() {
            return here;
        }
        // A chain an agent on another computer started goes on from how deep it was there: its
        // top, or the thread that top was handed off from (a handoff starts no deeper).
        let mut top = id.to_string();
        for _ in 0..=here {
            match up(&top) {
                Some(p) => top = p,
                None => break,
            }
        }
        for _ in 0..=16 {
            if let Some(start) = self.machine_start_of(&top) {
                return here + start.depth;
            }
            let before = self
                .thread(&top)
                .cloned()
                .or_else(|| self.store.thread(&top).ok().flatten())
                .and_then(|t| t.continued_from);
            match before {
                Some(p) => top = p,
                None => break,
            }
        }
        here
    }

    /// `caller` as a thread whose agent may start threads of the user's own: one the user can
    /// see in the sidebar (not a sub-agent or a side chat).
    fn may_spawn(&self, caller: &str, what: &str) -> Result<Thread, String> {
        let t = self
            .thread(caller)
            .cloned()
            .ok_or("This thread isn't in Trek any more.")?;
        if t.parent_id.is_some() {
            return Err(format!(
                "You're a sub-agent (started with delegate_task): you can't {what}. Do your task and report back; the agent that started you decides what's next."
            ));
        }
        if t.side_of.is_some() {
            return Err(format!("A side chat can't {what}."));
        }
        Ok(t)
    }

    /// Threads `caller`'s agent started (and their continuations), oldest first.
    /// Those on other computers paired with Trek too (`on_machines`).
    pub fn started_threads(&self, caller: &str) -> Vec<&Thread> {
        let mut out: Vec<&Thread> = self
            .threads
            .iter()
            .chain(self.machines.list.iter().flat_map(|m| m.threads.iter()))
            .filter(|t| {
                t.started_by.as_deref() == Some(caller)
                    || t.continued_from.as_deref() == Some(caller)
            })
            .collect();
        out.sort_by_key(|t| self.started_at(t));
        out
    }

    /// When the user last wrote in `id` (wake-ups and asides don't count).
    fn last_asked(&self, id: &str) -> Option<i64> {
        self.live.get(id).and_then(|l| {
            l.items.iter().rev().find_map(|i| match i {
                Item::User {
                    text,
                    at,
                    aside: false,
                    ..
                } if !orch::is_wake(text) => Some(at.unwrap_or(0)),
                _ => None,
            })
        })
    }

    /// Messages `id` was sent that started its turns: its first (a brief, say) and the user's since.
    fn prompts(&self, id: &str) -> usize {
        let items = match self.live.get(id).filter(|l| l.loaded) {
            Some(l) => l.items.to_vec(),
            None => self.store.items(id).unwrap_or_default(),
        };
        items
            .iter()
            .filter(|i| matches!(i, Item::User { text, aside: false, .. } if !orch::is_wake(text)))
            .count()
    }

    /// Handoffs in a row that led to `id`, with no word from the user in any of the threads.
    fn handoffs_in_a_row(&self, id: &str) -> usize {
        let mut n = 0;
        let mut at = id.to_string();
        while let Some(t) = self
            .thread(&at)
            .cloned()
            .or_else(|| self.store.thread(&at).ok().flatten())
        {
            let Some(from) = t.continued_from.clone() else {
                break;
            };
            // The user (or the agent that started it) said something there besides the brief.
            if self.prompts(&at) > 1 || n > 16 {
                break;
            }
            n += 1;
            at = from;
        }
        n
    }

    /// `caller`, if its agent may start another thread now: not too deep a chain of them, not
    /// too many at work, nor started since the user's last message (here and on other computers
    /// alike, starts a machine hasn't answered yet included).
    fn start_caps(&self, caller: &str) -> Result<Thread, String> {
        let parent = self.may_spawn(caller, "start threads")?;
        let depth = self.lineage_depth(caller);
        if depth >= MAX_DEPTH {
            return Err(format!(
                "This thread is {depth} levels down a chain of threads that agents started, and Trek allows no deeper: do this part yourself, or leave it for the user."
            ));
        }
        let asked = self.starting(caller);
        let running = asked
            + self
                .started_threads(caller)
                .into_iter()
                .filter(|t| {
                    t.started_by.as_deref() == Some(caller)
                        && self.thread_state(&t.id) == ThreadState::Working
                })
                .count();
        if running >= MAX_RUNNING {
            return Err(format!(
                "This thread already has {running} threads it started at work, the most Trek allows at once. Wait for one to finish (read_thread with wait true), then start the next."
            ));
        }
        let since = self.last_asked(caller);
        let started = asked
            + self
                .started_threads(caller)
                .into_iter()
                .filter(|t| {
                    t.continued_from.is_none() && since.is_none_or(|s| self.started_at(t) >= s)
                })
                .count();
        if started >= MAX_PER_REQUEST {
            return Err(format!(
                "You've started {MAX_PER_REQUEST} threads since the user's last message, the most Trek allows. Report what you have and let the user decide what's next."
            ));
        }
        Ok(parent)
    }

    /// Start a thread of the user's own for `caller`'s agent, as `params` ask (`start_thread`).
    /// Returns its id.
    pub fn start_agent_thread(
        &mut self,
        caller: &str,
        params: &Value,
        cx: &mut Context<Self>,
    ) -> Result<String, String> {
        let parent = self.start_caps(caller)?;
        let text = |k: &str| {
            params
                .get(k)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
        };
        let prompt = text("prompt")
            .ok_or("start_thread needs a prompt: the thread's whole task, complete on its own.")?;
        let title = text("title").map(|t| t.chars().take(80).collect::<String>());
        let notify = params.get("notify").and_then(Value::as_bool) != Some(false);
        // A Google thread on a personal plan would be woken by the thread's news (`trek_core::google`).
        if notify {
            google::check(&parent.agent, parent.cwd.as_deref(), Driver::Orchestrator)?;
        }
        let agent = self.resolve_agent(text("agent"), &parent.agent)?;
        google::check(&agent, parent.cwd.as_deref(), Driver::StartThread)?;
        let (model, effort) = self.pick_model(&agent, &parent, text("model"), text("effort"))?;
        let account = self.account_after(&parent, &agent);
        if let Some(why) = self.at_limit(&agent, account.as_deref(), model.as_deref()) {
            return Err(why);
        }
        // Another project Trek knows, by name or folder; else this thread's (its main checkout,
        // for a thread in a worktree: the new thread gets a worktree of its own, or none).
        let own = self.draft_folder(&parent);
        let folder = match text("project") {
            Some(p) => Some(self.find_project(p)?),
            None => own.clone(),
        };
        let elsewhere = folder != own;
        let worktree = params.get("worktree").and_then(Value::as_bool) == Some(true);
        // Its starter hears when it's done unless it asked not to (`notify`, above).
        if worktree && !super::in_repo(folder.as_deref()) {
            let name = folder
                .as_deref()
                .map(trek_core::paths::tildify)
                .unwrap_or_else(|| "This thread's folder".into());
            return Err(format!(
                "{name} isn't a git repository, so there's no worktree to make: start it without worktree."
            ));
        }
        let prefs = Prefs {
            agent,
            model,
            effort,
            // Never more access than the thread that starts it has, and in another project,
            // asking first (`started_level`).
            hand_holding: started_level(parent.hand_holding, elsewhere),
            // In plan mode, it plans too: nothing it does goes past what its starter may do.
            plan: self.live.get(caller).is_some_and(|l| l.plan),
            fast: false,
            worktree,
            account,
        };
        let by = caller.to_string();
        let named = title.clone();
        // What its starter knows is in its prompt.
        let kept_from_muse = self.kept_from_muse(&parent);
        // Only one of Muse's that the person let have Trek's tools gets here.
        let muse = (parent.from_muse, parent.muse_allowed);
        // A worktree's branch is named after the title when there is one.
        let id = self
            .make_thread(
                folder,
                prefs,
                title.as_deref().unwrap_or(prompt),
                false,
                move |t| {
                    t.started_by = Some(by);
                    t.notify_starter = notify;
                    t.kept_from_muse = kept_from_muse;
                    (t.from_muse, t.muse_allowed) = muse;
                    if let Some(title) = named {
                        t.title = title;
                    }
                },
                cx,
            )
            .map_err(|e| e.to_string())?;
        let new_title = self
            .thread(&id)
            .map(|t| t.title.clone())
            .unwrap_or_default();
        self.link_rows(
            caller,
            &parent.title,
            Link::Started,
            &id,
            &new_title,
            Link::StartedBy,
            cx,
        );
        if notify {
            self.awaited.insert(id.clone());
        }
        let first = Queued::sent_by(self.sender(caller), prompt);
        self.deliver(&id, first, None, false, cx);
        Ok(id)
    }

    /// The folder of the project `name` (by name, or by path) among those Trek knows.
    fn find_project(&self, name: &str) -> Result<std::path::PathBuf, String> {
        let want = std::path::Path::new(name);
        let found = self
            .projects
            .iter()
            .find(|p| p.path == want || trek_core::paths::tildify(&p.path) == name)
            .or_else(|| {
                self.projects
                    .iter()
                    .find(|p| p.name.eq_ignore_ascii_case(name))
            });
        match found {
            Some(p) if p.path.is_dir() => Ok(p.path.clone()),
            Some(p) => Err(format!(
                "The project “{}” isn't at {} any more.",
                p.name,
                p.path.display()
            )),
            None => {
                let known: Vec<String> = self
                    .workspace_projects()
                    .iter()
                    .map(|p| format!("{} ({})", p.name, trek_core::paths::tildify(&p.path)))
                    .collect();
                Err(format!(
                    "Trek knows no project “{name}”. These it knows: {}.",
                    if known.is_empty() {
                        "none yet".to_string()
                    } else {
                        known.join(", ")
                    }
                ))
            }
        }
    }

    /// The rows linking `from` and `to`: `from_link` in `from`'s transcript (after its agent's
    /// call), `to_link` at the start of `to`'s.
    #[allow(clippy::too_many_arguments)]
    fn link_rows(
        &mut self,
        from: &str,
        from_title: &str,
        from_link: Link,
        to: &str,
        to_title: &str,
        to_link: Link,
        cx: &mut Context<Self>,
    ) {
        if let Some(live) = self.live.get_mut(to) {
            live.items.push(lineage::row(to_link, from, from_title));
            live.revision += 1;
        }
        self.persist_items(to, cx);
        self.push_row(from, lineage::row(from_link, to, to_title), cx);
    }

    /// Move `caller`'s work to a fresh thread with the brief its agent wrote (`handoff`). The new
    /// thread works in the same folder (worktree and all) and is shown if `caller` was. Returns
    /// its id.
    pub fn handoff(
        &mut self,
        caller: &str,
        params: &Value,
        cx: &mut Context<Self>,
    ) -> Result<String, String> {
        let parent = self.may_spawn(caller, "hand off")?;
        crate::privacy::count_action("handoff");
        let text = |k: &str| {
            params
                .get(k)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
        };
        let brief = text("brief").ok_or("handoff needs a brief: the goal, what's done, decisions, the files that matter and the next steps, complete on its own.")?;
        let since = self.last_asked(caller);
        if let Some(done) = self.threads.iter().find(|t| {
            t.continued_from.as_deref() == Some(caller) && since.is_none_or(|s| t.created_at >= s)
        }) {
            return Err(format!(
                "This thread already handed off to “{}” (id {}). End your turn: the work goes on there.",
                done.title, done.id
            ));
        }
        let row = self.handoffs_in_a_row(caller);
        if row >= MAX_HANDOFFS_IN_A_ROW {
            return Err(format!(
                "This work has been handed off {row} times in a row without a word from the user, the most Trek allows. Stop here and tell the user where things stand."
            ));
        }
        let agent = self.resolve_agent(text("agent"), &parent.agent)?;
        google::check(&agent, parent.cwd.as_deref(), Driver::Handoff)?;
        let (model, effort) = self.pick_model(&agent, &parent, text("model"), text("effort"))?;
        let account = self.account_after(&parent, &agent);
        if let Some(why) = self.at_limit(&agent, account.as_deref(), model.as_deref()) {
            return Err(why);
        }
        // Its project's, as a fork's is: it works in the same folder, worktree and all.
        let project = self.project_dir(&parent);
        let mut t = self
            .store
            .create_thread(
                project.as_deref(),
                agent,
                model,
                effort,
                self.level_for(Some(caller), parent.hand_holding),
            )
            .map_err(|e| format!("Couldn't start the new thread: {e}"))?;
        t.title = text("title")
            .map(|t| t.chars().take(80).collect())
            .unwrap_or_else(|| parent.title.clone());
        t.account = account;
        t.cwd = parent.cwd.clone();
        t.worktree = parent.worktree.clone();
        // The thread that started this one follows its continuation too.
        t.started_by = parent.started_by.clone();
        t.continued_from = Some(caller.to_string());
        // An editor chat's work goes on in another editor chat.
        t.editor_chat = parent.editor_chat;
        (t.from_muse, t.muse_allowed) = (parent.from_muse, parent.muse_allowed);
        t.kept_from_muse = self.kept_from_muse(&parent);
        self.store
            .save_thread(&t)
            .map_err(|e| format!("Couldn't start the new thread: {e}"))?;
        let (id, title) = (t.id.clone(), t.title.clone());
        self.reload(cx);
        let (plan, fast) = self
            .live
            .get(caller)
            .map_or((false, false), |l| (l.plan, l.fast));
        let live = self.live.entry(id.clone()).or_default();
        live.loaded = true;
        live.plan = plan;
        live.fast = fast;
        self.link_rows(
            caller,
            &parent.title,
            Link::ContinuedIn,
            &id,
            &title,
            Link::ContinuedFrom,
            cx,
        );
        // The old thread's turn ending isn't news: its work goes on in the new one. (A handoff's
        // thread wakes nobody: the thread it continues is done.)
        if let Some(l) = self
            .live
            .get_mut(caller)
            .filter(|l| l.turn_started.is_some())
        {
            l.quiet_turn = true;
        }
        // The new thread can search this one's transcript for anything exact the brief left out.
        let log = self.transcript_log(caller, cx);
        let from = log
            .as_ref()
            .map(|(path, lines)| (caller, path.as_path(), *lines));
        let first = Queued::sent_by(self.sender(caller), lineage::handoff_prompt(brief, from));
        self.deliver(&id, first, None, false, cx);
        // The user looking at the old thread follows the work to the new one; anywhere else, a
        // toast says where it went.
        if self.in_main(caller) {
            // Taken off it by its own handoff, the user has seen all it has to say: its last
            // words (the agent's own "handed off") leave it read.
            match self
                .live
                .get_mut(caller)
                .filter(|l| l.turn_started.is_some())
            {
                Some(l) => l.seen_at_turn_end = true,
                None => {
                    self.mutate_thread(caller, cx, |t| t.last_seen_at = now_ms().max(t.updated_at))
                }
            }
            if !self.split_hand_off(caller, &id, cx) {
                self.open_thread_here(&id, cx);
            }
        } else {
            cx.emit(WorkspaceEvent::Toast {
                message: t!("handed-off", title = title),
                undo: Some(UndoAction::OpenThread(id.clone())),
            });
        }
        Ok(id)
    }

    /// `id`, if `caller`'s agent may follow it: a thread it started, or handed off to.
    fn follows(&self, caller: &str, id: &str) -> Result<&Thread, String> {
        if crate::machines::is_remote(id) {
            return self.follows_on_machine(caller, id);
        }
        let known = self
            .thread(id)
            .cloned()
            .or_else(|| self.store.thread(id).ok().flatten());
        let ours = known.as_ref().is_some_and(|t| {
            t.started_by.as_deref() == Some(caller) || t.continued_from.as_deref() == Some(caller)
        });
        if id.is_empty() || !ours {
            return Err(format!(
                "This thread didn't start a thread “{id}”. Use the id start_thread or handoff returned (list_threads finds them)."
            ));
        }
        self.thread(id)
            .ok_or_else(|| "That thread was archived or deleted.".to_string())
    }

    /// Where thread `id` stands.
    pub fn thread_state(&self, id: &str) -> ThreadState {
        // One an agent here started on another computer: as its row says there.
        if crate::machines::is_remote(id) && self.agent_started_there(id) {
            return self.machine_thread_state(id);
        }
        let Some(t) = self.thread(id) else {
            return ThreadState::Finished;
        };
        let live = self.live.get(id);
        if t.run_state == RunState::NeedsYou || live.is_some_and(|l| !l.permissions.is_empty()) {
            return ThreadState::NeedsApproval;
        }
        if t.paused.is_some() {
            return ThreadState::Paused;
        }
        let busy = live.is_some_and(|l| {
            l.turn_started.is_some() || l.preparing || l.background_agents().next().is_some()
        });
        // Messages waiting to go are work on its way (behind a turn, or once its history is read
        // or its agent updated). Not ones held because its worktree's folder is gone: those wait
        // on the user, for as long as it takes, with no turn and no process behind them.
        // Nor ones agents sent that a stop or a failure left here: they wait on the user too.
        let queued = live.is_some_and(|l| {
            l.queued.iter().any(|q| !q.from_agent())
                || (!l.queued.is_empty() && self.holds_queue(id))
        }) && !super::worktree_missing(t);
        if busy || queued || t.run_state == RunState::Working || self.waiting(id) {
            return ThreadState::Working;
        }
        if t.run_state == RunState::Failed {
            return ThreadState::Failed;
        }
        ThreadState::Finished
    }

    /// `id`'s last answer: what it said in its last turn, or why that failed.
    pub(super) fn thread_answer(&self, id: &str) -> Option<String> {
        let items = match self.live.get(id).filter(|l| l.loaded) {
            Some(l) => l.items.to_vec(),
            None => self.store.items(id).unwrap_or_default(),
        };
        match self.thread_state(id) {
            ThreadState::Failed => {
                orch::last_error(&items).or_else(|| orch::final_answer(&items, None))
            }
            _ => orch::final_answer(&items, None),
        }
    }

    /// A thread as the lineage tools describe it; with its last answer (capped) when `answer`.
    fn thread_json(&self, id: &str, answer: bool) -> Value {
        let Some(t) = self.thread(id) else {
            return json!({ "id": id, "status": "archived" });
        };
        let state = self.thread_state(id);
        let mut v = json!({
            "id": id,
            // Opens the thread in Trek (`deep_link`): an agent can show it to the user.
            "link": format!("trek://thread/{id}"),
            "title": t.title,
            "status": state.key(),
            "agent": t.agent.key(),
            "model": self.model_label(t),
            "effort": t.effort.as_str(),
            "access": t.hand_holding.label(),
        });
        if let Some(p) = self.project_dir(t) {
            v["project"] = json!(trek_core::paths::tildify(&p));
        }
        if let Some(w) = &t.worktree {
            v["worktree_branch"] = json!(w.branch);
        }
        if let Some(from) = &t.continued_from {
            v["continued_from"] = json!(from);
        }
        if let Some(next) = self
            .threads
            .iter()
            .find(|n| n.continued_from.as_deref() == Some(id))
        {
            v["continued_in"] = json!(next.id);
        }
        // Its history is read only for an answer that's wanted: it can be thousands of items.
        if let Some(a) = (answer && state != ThreadState::Working)
            .then(|| self.thread_answer(id))
            .flatten()
        {
            v["answer"] = json!(orch::cap(
                &a,
                orch::RESULT_CAP,
                "Open the thread for the rest."
            ));
        }
        self.add_waits(t, state, &mut v);
        if crate::machines::is_remote(id) {
            self.machine_json(id, &mut v);
        }
        v
    }

    /// Adds to `v` what holds thread `t` up: its folder gone, messages waiting.
    fn add_waits(&self, t: &Thread, state: ThreadState, v: &mut Value) {
        let waiting = self.messages_waiting(&t.id);
        if waiting > 0 {
            v["messages_waiting"] = json!(waiting);
        }
        if state != ThreadState::Working && super::worktree_missing(t) {
            v["note"] = json!(WORKTREE_GONE);
        } else if self.left_from_agents(&t.id) > 0 {
            v["note"] = json!(
                "Messages from agents wait there with no turn to go into: they go with the user's next message, when the user sends them, or with your next one."
            );
        }
    }

    /// What every row of `list_threads` says: which it is, how it stands and since when.
    fn row(&self, t: &Thread, state: ThreadState) -> Value {
        let ended = matches!(state, ThreadState::Finished | ThreadState::Failed);
        json!({
            "id": t.id,
            "title": t.title,
            "status": state.key(),
            "model": self.model_label(t),
            (if ended { "ended" } else { "since" }): trek_time::since(t.updated_at).said().as_str(),
        })
    }

    /// A thread as `list_threads` lists it: enough to pick one. `thread_status` has the rest.
    /// Never reads a history: a thread that has led others for weeks has hundreds of them.
    fn thread_row(&self, t: &Thread, state: ThreadState, caller: &str) -> Value {
        let mut v = self.row(t, state);
        if t.continued_from.as_deref() == Some(caller) {
            v["relation"] = json!("handed_off_to");
        }
        if let Some(next) = self
            .threads
            .iter()
            .find(|n| n.continued_from.as_deref() == Some(t.id.as_str()))
        {
            v["continued_in"] = json!(next.id);
        }
        let home = self.thread(caller).and_then(|c| self.project_dir(c));
        if let Some(p) = self.project_dir(t).filter(|p| home.as_ref() != Some(p)) {
            v["project"] = json!(trek_core::paths::tildify(&p));
        }
        if let Some(w) = &t.worktree {
            v["worktree_branch"] = json!(w.branch);
        }
        self.add_waits(t, state, &mut v);
        if crate::machines::is_remote(&t.id) {
            self.machine_json(&t.id, &mut v);
        }
        v
    }

    /// What `caller`'s agent has going (`list_threads`): its threads and running sub-agents, those
    /// at work first, then those waiting on the user, paused, failed lately, and the last few that
    /// finished. The others are counted, and listed when it asks (`status`, `find`, `limit`).
    pub fn list_threads(&self, caller: &str, asked: &Value) -> Result<Value, String> {
        let find = (asked.get("find").and_then(Value::as_str))
            .map(str::trim)
            .filter(|f| !f.is_empty());
        let limit = (asked.get("limit").and_then(Value::as_u64))
            .map(|n| (n as usize).clamp(1, lineage::LIST_MOST));
        // `None`: what's going on now.
        let want = match asked.get("status").and_then(Value::as_str).map(str::trim) {
            None | Some("") => find.map(|_| Listed::All),
            Some("live") => None,
            Some("all") => Some(Listed::All),
            Some("working") => Some(Listed::In(ThreadState::Working)),
            Some("waiting" | "waiting_for_approval") => {
                Some(Listed::In(ThreadState::NeedsApproval))
            }
            Some("paused") => Some(Listed::In(ThreadState::Paused)),
            Some("failed") => Some(Listed::In(ThreadState::Failed)),
            Some("finished") => Some(Listed::In(ThreadState::Finished)),
            Some(other) => {
                return Err(format!(
                    "No status “{other}”: live (the default), working, waiting, paused, failed, finished or all."
                ));
            }
        };

        // Each with its state, those at work first and the latest first among each.
        let mut started: Vec<(ThreadState, &Thread)> = self
            .started_threads(caller)
            .into_iter()
            .map(|t| (self.thread_state(&t.id), t))
            .collect();
        let count = |state| started.iter().filter(|(s, _)| *s == state).count();
        let counts = json!({
            "working": count(ThreadState::Working),
            "waiting": count(ThreadState::NeedsApproval),
            "paused": count(ThreadState::Paused),
            "failed": count(ThreadState::Failed),
            "finished": count(ThreadState::Finished),
        });
        let at_work = started
            .iter()
            .filter(|(s, t)| *s == ThreadState::Working && t.started_by.as_deref() == Some(caller))
            .count();
        started.extend(self.running_children(caller).into_iter().map(|t| {
            let state = match self.task_state(&t.id) {
                TaskState::NeedsYou => ThreadState::NeedsApproval,
                _ => ThreadState::Working,
            };
            (state, t)
        }));
        // One that ended with messages still waiting in it isn't done with: it waits on the user
        // too.
        let held: HashSet<&str> = started
            .iter()
            .filter(|(s, t)| {
                matches!(s, ThreadState::Finished | ThreadState::Failed)
                    && self.messages_waiting(&t.id) > 0
            })
            .map(|(_, t)| t.id.as_str())
            .collect();
        started.sort_by_key(|(state, t)| {
            let place = match state {
                _ if held.contains(t.id.as_str()) => 1,
                ThreadState::Working => 0,
                ThreadState::NeedsApproval => 1,
                ThreadState::Paused => 2,
                ThreadState::Failed => 3,
                ThreadState::Finished => 4,
            };
            (place, std::cmp::Reverse((t.updated_at, t.created_at)))
        });

        let lately = trek_core::store::now_ms() - lineage::FAILED_LATELY_MS;
        let named = |t: &Thread| {
            let branch = t.worktree.as_ref().map_or("", |w| w.branch.as_str());
            find.is_none_or(|f| lineage::matches(f, &[&t.title, branch]))
        };
        let mut shown: Vec<&(ThreadState, &Thread)> = started
            .iter()
            .filter(|(_, t)| named(t))
            .filter(|(state, t)| match want {
                Some(Listed::All) => true,
                Some(Listed::In(s)) => *state == s,
                None => match state {
                    _ if held.contains(t.id.as_str()) => true,
                    ThreadState::Finished => false,
                    ThreadState::Failed => t.updated_at >= lately,
                    _ => true,
                },
            })
            .collect();
        if want.is_none() {
            // The latest to finish come after, up to the number it asked for.
            let room = limit.map_or(lineage::LIST_FINISHED, |n| n.saturating_sub(shown.len()));
            shown.extend(
                started
                    .iter()
                    .filter(|(state, t)| {
                        *state == ThreadState::Finished && !held.contains(t.id.as_str()) && named(t)
                    })
                    .take(room),
            );
        }
        let found = shown.len();
        shown.truncate(limit.unwrap_or(lineage::LIST_USUAL));
        let threads: Vec<Value> = shown
            .iter()
            .map(|(state, t)| {
                if t.parent_id.as_deref() != Some(caller) {
                    return self.thread_row(t, *state, caller);
                }
                let mut v = self.row(t, *state);
                v["sub_agent"] = json!(true);
                v
            })
            .collect();
        let listed = threads.len();

        let me = self.thread(caller);
        let depth = self.lineage_depth(caller);
        let mut v = json!({
            "threads": threads,
            "counts": counts,
            // Opens one in Trek (`deep_link`): an agent can show it to the user.
            "link": "trek://thread/<id>",
            "this_thread": {
                "id": caller,
                "started_by": me.and_then(|t| t.started_by.clone()),
                "continued_from": me.and_then(|t| t.continued_from.clone()),
                "depth": depth,
                "max_depth": MAX_DEPTH,
                "can_start_threads": depth < MAX_DEPTH && me.is_some_and(|t| t.parent_id.is_none() && t.side_of.is_none()),
                "working": at_work,
                "max_working": MAX_RUNNING,
            },
        });
        // Asked for by status or words: how many more fit. Otherwise: how many there are besides.
        let rest = match want {
            Some(_) => found - listed,
            None => started.iter().filter(|(_, t)| named(t)).count() - listed,
        };
        if rest > 0 {
            v["not_listed"] = json!(rest);
            v["note"] = json!(match want {
                Some(_) if listed == lineage::LIST_MOST => "More match: narrow it with find.",
                Some(_) => "More match: raise limit, or narrow it with find.",
                None => "The others ended earlier or didn't fit: status, find or limit lists them.",
            });
        }
        // Other computers paired with Trek (`machine`); the projects of those online come with
        // this one's.
        let (machines, theirs) = self.machines_json();
        if !machines.is_empty() {
            v["machines"] = json!(machines);
        }
        if asked.get("projects").and_then(Value::as_bool) == Some(true) {
            let mut projects: Vec<Value> = self
                .workspace_projects()
                .iter()
                .map(|p| json!({ "name": p.name, "path": trek_core::paths::tildify(&p.path) }))
                .collect();
            projects.extend(theirs);
            v["projects"] = json!(projects);
        }
        Ok(v)
    }

    pub fn thread_status(&self, caller: &str, id: &str) -> Result<Value, String> {
        self.follows(caller, id)?;
        let mut v = self.thread_json(id, false);
        if v.get("messages_waiting").is_none() {
            v["messages_waiting"] = json!(self.messages_waiting(id));
        }
        if self.user_stopped(id) {
            v["stopped_by_user"] = json!(true);
        }
        match self.thread_state(id) {
            ThreadState::Working => {
                // What it's doing right now: its latest step.
                let step = self.live.get(id).and_then(|l| {
                    l.items.iter().rev().find_map(|i| match i {
                        Item::Tool {
                            id, title, detail, ..
                        } if lineage::of_row(id).is_none() => {
                            Some(orch::preview(&format!("{title} {detail}"), 120))
                        }
                        _ => None,
                    })
                });
                // On a machine, what its row says it does now when its transcript doesn't.
                let step = step.or_else(|| self.machine_step(id));
                if let Some(s) = step {
                    v["latest_step"] = json!(s);
                }
            }
            _ => {
                if let Some(a) = self.thread_answer(id) {
                    v["preview"] = json!(orch::preview(&a, orch::PREVIEW_CAP));
                }
            }
        }
        Ok(v)
    }

    pub fn read_thread(&self, caller: &str, id: &str) -> Result<Value, String> {
        self.follows(caller, id)?;
        let mut v = self.thread_json(id, true);
        // On a machine out of reach, no wait would end sooner: its note says so (`machine_json`).
        let offline = crate::machines::is_remote(id) && self.machines.reachable_row(id).is_none();
        if self.thread_state(id) == ThreadState::Working && !offline {
            v["note"] =
                json!("Still working. Call read_thread with wait true to wait for its answer.");
        }
        Ok(v)
    }

    /// Send `prompt` to thread `id` for `caller`'s agent, as if the user typed it there: only to
    /// a thread it started, never to one Trek imported, and not over a request the user hasn't
    /// answered (the message would answer it). At work, the thread gets it as `when` says
    /// (`follow_ups::When`: into the running turn, unless it asks otherwise), and the result says
    /// what became of it.
    pub fn send_to_thread(
        &mut self,
        caller: &str,
        id: &str,
        prompt: Option<&str>,
        when: Option<&str>,
        cx: &mut Context<Self>,
    ) -> Result<Value, String> {
        let t = self.follows(caller, id)?.clone();
        if t.started_by.as_deref() != Some(caller)
            || t.source != ThreadSource::Trek
            || t.imported_title.is_some()
        {
            return Err("You can only message threads you started with start_thread.".into());
        }
        google::check(&t.agent, t.cwd.as_deref(), Driver::SendToThread)?;
        let prompt = (prompt.map(str::trim).filter(|p| !p.is_empty()))
            .ok_or("send_to_thread needs a prompt: the message.")?;
        let when = match when {
            Some(w) => When::parse(w).ok_or_else(|| {
                format!("“{w}” isn't a way to send it. when is now, after_turn or stop_first.")
            })?,
            None => When::default(),
        };
        // Held, it would wait for good: no turn can start in a folder that isn't there.
        if super::worktree_missing(&t) {
            return Err(format!(
                "{WORKTREE_GONE} Start a new thread if there's more to do."
            ));
        }
        if self.thread_state(id) == ThreadState::NeedsApproval {
            return Err("It's waiting on the user (an approval or a question): only they can answer that. Try again once they have.".into());
        }
        // The agent that sent it hears how this goes, as it heard of the thread's first work.
        if t.notify_starter {
            self.awaited.insert(id.to_string());
        }
        let message = Queued::sent_by(self.sender(caller), prompt);
        let delivery = self.send_from_agent(id, message, when, cx);
        let mut v = self.thread_json(id, false);
        v["delivery"] = json!(delivery.key());
        v["note"] = json!(delivery.note());
        Ok(v)
    }

    /// A turn of `id` ended (`interrupted`: stopped), or it asked the user something. Unless it's
    /// still at work, calls waiting on it get its answer; if none was waiting and the agent that
    /// started it awaits its work (`awaited`), that agent is woken with how it stands, as it is by
    /// a sub-agent's report.
    pub(super) fn lineage_turn_ended(
        &mut self,
        id: &str,
        interrupted: bool,
        cx: &mut Context<Self>,
    ) {
        let state = self.thread_state(id);
        if state == ThreadState::Working {
            return;
        }
        let mut heard = false;
        if let Some(waiters) = self.thread_waiters.remove(id) {
            let answer = self.thread_json(id, true);
            for w in waiters {
                heard |= w.try_send(Reply::Done(Ok(answer.clone()))).is_ok();
            }
        }
        // Its answer reached the agent in a call, or the user stopped it: no message needed.
        let finished = matches!(state, ThreadState::Finished | ThreadState::Failed);
        if heard || interrupted {
            if finished || interrupted {
                self.awaited.remove(id);
            }
            return;
        }
        if !self.awaited.contains(id)
            || !matches!(
                state,
                ThreadState::Finished | ThreadState::Failed | ThreadState::NeedsApproval
            )
        {
            return;
        }
        // Done with this stretch of work: the next wake-up waits for the next send_to_thread.
        if finished {
            self.awaited.remove(id);
        }
        self.wake_starter(id, state, cx);
    }

    /// Wake the agent that started `id` with how it stands (`state`): in line with its
    /// sub-agents' reports (`gather_wakes`), kept in the store until it hears it. Not for a
    /// handoff's thread, not for a starter that's gone or isn't the user's own thread, and not
    /// past `MAX_PER_REQUEST` such wake-ups since the user's last message there.
    fn wake_starter(&mut self, id: &str, state: ThreadState, cx: &mut Context<Self>) {
        self.wake_starter_with(id, state, None, cx);
    }

    /// `wake_starter`, saying `said` (how it stands, and what to tell) rather than what `state`
    /// says.
    pub(super) fn wake_starter_with(
        &mut self,
        id: &str,
        state: ThreadState,
        said: Option<(&'static str, Outcome)>,
        cx: &mut Context<Self>,
    ) {
        let Some(t) = self.thread(id).cloned() else {
            return;
        };
        // A handoff here wakes nobody (the thread it continues is done); one on another computer
        // is followed in its place (`machine_handoffs`).
        let Some(parent) = t.started_by.clone().filter(|_| {
            t.notify_starter && (t.continued_from.is_none() || crate::machines::is_remote(id))
        }) else {
            return;
        };
        if self
            .thread(&parent)
            .is_none_or(|p| p.archived_at.is_some() || p.parent_id.is_some() || p.side_of.is_some())
        {
            return;
        }
        let pending = self.wakes.get(&parent).map_or(0, |w| {
            w.iter()
                .filter(|r| r.thread.is_some() && r.id != id)
                .count()
        });
        if self.thread_wakes_since_asked(&parent) + pending >= MAX_PER_REQUEST {
            tracing::info!(
                "not waking {parent} for thread {id}: {MAX_PER_REQUEST} wake-ups since the user's last message"
            );
            return;
        }
        // Cut off on another computer (Trek closed there): not finished, whatever it said.
        let cut = (crate::machines::is_remote(id)
            && self.machine_cut(id) == Some(on_machines::Cut::Closed))
        .then_some("interrupted");
        let (key, outcome) = match said {
            Some((key, outcome)) => (key, outcome),
            None => (cut.unwrap_or(state.key()), self.wake_outcome(id, state)),
        };
        // A thread on another computer says which: "Opus 5.5 on Studio PC".
        let model = match self.machines.name_of(id) {
            Some(name) => format!("{} on {name}", self.model_label(&t)),
            None => self.model_label(&t),
        };
        let report = Report {
            id: id.to_string(),
            title: t.title.clone(),
            model,
            outcome,
            thread: Some(key.into()),
        };
        if let Err(e) = self.store.hold_report(&parent, &report) {
            tracing::warn!("keep the thread's report: {e:#}");
        }
        // The latest news of a thread replaces any still on its way.
        let line = self.wakes.entry(parent.clone()).or_default();
        line.retain(|r| r.id != id);
        line.push(report);
        self.gather_wakes(&parent, cx);
    }

    /// What a thread's wake-up says of it, as it stands (`state`).
    fn wake_outcome(&self, id: &str, state: ThreadState) -> Outcome {
        match state {
            ThreadState::Failed => Outcome::Failed(
                self.thread_answer(id)
                    .unwrap_or_else(|| "It stopped without saying why.".into()),
            ),
            ThreadState::NeedsApproval => {
                let asked = self
                    .live
                    .get(id)
                    .and_then(|l| l.permissions.first())
                    .map(|p| {
                        if p.detail.is_empty() {
                            p.title.to_string()
                        } else {
                            format!("{}: {}", p.title, p.detail)
                        }
                    })
                    // A machine's thread whose card isn't drawn here: what its row says it asks.
                    .or_else(|| self.machines.needs_text(id).map(str::to_string));
                Outcome::Done(asked.unwrap_or_else(|| "a request".into()))
            }
            _ => Outcome::Done(
                self.thread_answer(id)
                    .unwrap_or_else(|| "(It finished without saying anything.)".into()),
            ),
        }
    }

    /// Wake-ups about threads it started that `id`'s agent has had since the user last wrote there.
    fn thread_wakes_since_asked(&self, id: &str) -> usize {
        let Some(live) = self.live.get(id) else {
            return 0;
        };
        let mut n = 0;
        for i in live.items.iter().rev() {
            match i {
                Item::User { text, .. } if orch::is_thread_wake(text) => {
                    n += text
                        .matches(&format!("{}Thread “", orch::WAKE_PREFIX))
                        .count()
                }
                Item::User {
                    text, aside: false, ..
                } if !orch::is_wake(text) => break,
                _ => {}
            }
        }
        n
    }
}

/// Where the link in a lineage row leads, and how it reads in the transcript: the other thread's
/// title (as it is now, else as it was) and how it's doing.
pub struct LineageRow {
    pub link: Link,
    pub thread: String,
    /// It's still in Trek (not archived or deleted): the row opens it.
    pub open: bool,
    pub title: String,
    pub agent: Option<trek_core::AgentId>,
    /// "Working", "Finished"…; for the thread it came from, nothing.
    pub state: Option<ThreadState>,
}

impl LineageRow {
    pub fn read(ws: &Workspace, row_id: &str, detail: &str) -> Option<LineageRow> {
        let (link, thread) = lineage::of_row(row_id)?;
        let t = ws.thread(thread);
        Some(LineageRow {
            link,
            thread: thread.to_string(),
            open: t.is_some(),
            title: t
                .map(|t| t.title.clone())
                .unwrap_or_else(|| detail.to_string()),
            agent: t.map(|t| t.agent.clone()),
            state: t
                .filter(|_| link.answers_a_call())
                .map(|t| ws.thread_state(&t.id)),
        })
    }

    /// Open its thread, from the transcript of `scope`.
    pub fn go(ws: &mut Workspace, thread: &str, from_window: bool, cx: &mut Context<Workspace>) {
        if from_window {
            ws.show_in_main(Route::Thread(thread.to_string()), cx)
        } else {
            ws.open_thread_here(thread, cx)
        }
    }
}

/// The access level of a thread an agent starts at `parent`'s: the same in its own project. In
/// another project, Supervised unless the starter has Full access: an agent whose own edits
/// outside its project ask (Auto-accept edits, Auto) would otherwise get them made there unasked
/// by a thread it started.
fn started_level(parent: trek_core::HandHolding, elsewhere: bool) -> trek_core::HandHolding {
    use trek_core::HandHolding;
    if elsewhere && parent != HandHolding::FullAccess {
        HandHolding::Supervised
    } else {
        parent
    }
}

#[cfg(test)]
mod started_level_tests {
    use super::started_level;
    use trek_core::HandHolding;

    #[test]
    fn a_thread_started_in_another_project_asks_first() {
        for level in HandHolding::ALL {
            assert_eq!(started_level(level, false), level);
        }
        for level in [
            HandHolding::Supervised,
            HandHolding::AutoAcceptEdits,
            HandHolding::Auto,
        ] {
            assert_eq!(started_level(level, true), HandHolding::Supervised);
        }
        assert_eq!(
            started_level(HandHolding::FullAccess, true),
            HandHolding::FullAccess
        );
    }
}
