//! Threads of this computer that an agent on another computer paired with it starts and messages
//! (`agent_thread`, `agent_send`; feature `agent_threads`, `docs/MULTI-MACHINE.md`). The other
//! computer holds its agent to the same caps as an agent of its own (`lineage`, `on_machines`):
//! here such a thread is the user's own, as one an agent of this computer starts is, with the
//! agent's messages marked as its (`Queued::sent_by`, named "<its thread> on <its computer>").
//!
//! What the thread asks (an approval, a question, a plan) is the user's to answer, here or from
//! the other computer's screen: unlike what the user types from a phone (`send_typed_to`), an
//! agent's message never answers it, and isn't taken while one is up.

use super::super::follow_ups::When;
use super::{ThreadState, WORKTREE_GONE};
use crate::workspace::{Prefs, Workspace};
use gpui_kit::Context;
use trek_core::google::{self, Driver};
use trek_core::queue::{Queued, Sender};
use trek_core::{AgentId, HandHolding, ThreadSource};
use trek_remote as tr;

/// What a message from another computer's agent names as the thread that sent it: none of this
/// computer's threads goes by such an id.
const SENT_FROM: &str = "machine-agent:";

/// The agent of `from` as the sender of a message.
fn sender(from: &tr::AgentFrom) -> Sender {
    Sender {
        thread: format!("{SENT_FROM}{}", from.thread),
        name: from.label(),
    }
}

impl Workspace {
    /// Start a thread for another computer's agent (`agent_thread`), as `start_thread` starts one
    /// for an agent here: its prompt the first message, sent as the agent's. `access` is what
    /// the other computer asked for, already checked against this one's lock on Full access.
    /// Returns its id.
    pub fn agent_thread_from_machine(
        &mut self,
        req: tr::AgentThreadRequest,
        access: Option<HandHolding>,
        cx: &mut Context<Self>,
    ) -> tr::HostResult<String> {
        let tr::AgentThreadRequest {
            thread: req,
            title,
            from,
        } = req;
        let here = crate::words::words().this_computer;
        let prompt = req.text.trim();
        if prompt.is_empty() {
            return Err(tr::HostError::bad_request(
                "start_thread needs a prompt: the thread's whole task.",
            ));
        }
        // Its chain of started threads goes on here, under the cap it has there.
        let depth = usize::try_from(from.depth).unwrap_or(usize::MAX);
        if depth > trek_core::lineage::MAX_DEPTH {
            return Err(tr::HostError::bad_request(format!(
                "That thread is {depth} levels down a chain of threads that agents started, and Trek allows no deeper."
            )));
        }
        let agent = AgentId::from_key(&req.agent);
        if !self.ready_agents().contains(&agent) {
            return Err(tr::HostError::not_found(format!(
                "{} isn't set up on {here}",
                agent.display_name()
            )));
        }
        let project = match req.project_id.as_str() {
            "" => None,
            id => Some(
                self.project(id)
                    .map(|p| p.path.clone())
                    .ok_or_else(|| tr::HostError::not_found("No such project"))?,
            ),
        };
        if req.worktree && !crate::workspace::in_repo(project.as_deref()) {
            return Err(tr::HostError::bad_request(format!(
                "That project isn't a git repository on {here}, so there's no worktree to make: start it without worktree."
            )));
        }
        // A Google thread on a personal plan can't be driven by another agent (`trek_core::google`).
        google::check(&agent, project.as_deref(), Driver::StartThread)
            .map_err(tr::HostError::bad_request)?;
        let models = self.models_for(&agent);
        let model = match &req.model {
            Some(m)
                if !models.is_empty()
                    && !models
                        .iter()
                        .any(|i| crate::composer::same_model(m, &i.id)) =>
            {
                return Err(tr::HostError::not_found(format!(
                    "{m} isn't one of {}'s models on {here}",
                    agent.display_name()
                )));
            }
            Some(m) => Some(m.clone()),
            None => crate::composer::default_model(&models).map(|m| m.id.clone()),
        };
        let mut effort = match req.effort.as_deref() {
            Some(e) => trek_core::Effort::parse(e)
                .ok_or_else(|| tr::HostError::bad_request(format!("No effort called {e}")))?,
            None => self.draft_prefs.effort,
        };
        // An effort the model doesn't take becomes the nearest it does.
        if let Some(m) = model
            .as_ref()
            .and_then(|id| {
                models
                    .iter()
                    .find(|m| crate::composer::same_model(id, &m.id))
            })
            .filter(|m| !m.efforts.is_empty())
        {
            effort = effort.clamp_to(&m.efforts);
        }
        if let Some(why) = self.at_limit(&agent, None, model.as_deref()) {
            return Err(tr::HostError::conflict(why));
        }
        let worktree = req.worktree && project.is_some();
        let prefs = Prefs {
            agent,
            model,
            effort,
            // Asking first unless the other computer said otherwise (it asks for no more than its
            // agent has).
            hand_holding: access.unwrap_or(HandHolding::Supervised),
            plan: req.plan,
            fast: false,
            worktree,
            // On the agent's normal login here.
            account: None,
        };
        let named = title
            .map(|t| t.trim().chars().take(80).collect::<String>())
            .filter(|t| !t.is_empty());
        let shown = named.clone();
        let id = self
            .make_thread(
                project,
                prefs,
                shown.as_deref().unwrap_or(prompt),
                false,
                move |t| {
                    // What the agent there knows came with its prompt: not for Muse to look at.
                    t.kept_from_muse = true;
                    if let Some(title) = named {
                        t.title = title;
                    }
                },
                cx,
            )
            .map_err(|e| tr::HostError::other(e.to_string()))?;
        if depth > 0 {
            self.machines.agents.chain_depth.insert(id.clone(), depth);
        }
        let first = Queued::sent_by(sender(&from), prompt);
        self.deliver(&id, first, None, false, cx);
        self.threads_gen += 1;
        cx.notify();
        Ok(id)
    }

    /// A message from another computer's agent to a thread here (`agent_send`), sent as `when`
    /// says, as `send_to_thread` sends one of an agent here. Refused while the thread waits on
    /// the user: the message would answer what only they may.
    pub fn agent_send_from_machine(
        &mut self,
        req: tr::AgentSendRequest,
        cx: &mut Context<Self>,
    ) -> tr::HostResult<tr::AgentSent> {
        let tr::AgentSendRequest {
            thread_id,
            text,
            from,
            when,
        } = req;
        let Some(t) = self.thread(&thread_id).cloned() else {
            return Err(tr::HostError::not_found("No such thread"));
        };
        // Only a thread of this computer's own sidebar: not one it follows on yet another
        // machine, a sub-agent, a side chat or one another app made.
        if crate::machines::is_remote(&t.id)
            || t.parent_id.is_some()
            || t.side_of.is_some()
            || t.source != ThreadSource::Trek
            || t.imported_title.is_some()
            || t.archived_at.is_some()
        {
            return Err(tr::HostError::bad_request(
                "That thread can't take messages from an agent.",
            ));
        }
        let text = text.trim();
        if text.is_empty() {
            return Err(tr::HostError::bad_request(
                "send_to_thread needs a prompt: the message.",
            ));
        }
        if crate::workspace::worktree_missing(&t) {
            return Err(tr::HostError::conflict(format!(
                "{WORKTREE_GONE} Start a new thread if there's more to do."
            )));
        }
        if self.asks_for_secret(&t.id) || self.thread_state(&t.id) == ThreadState::NeedsApproval {
            return Err(tr::HostError::conflict(
                "It's waiting on the user (an approval or a question): only they can answer that. Try again once they have.",
            ));
        }
        google::check(&t.agent, t.cwd.as_deref(), Driver::SendToThread)
            .map_err(tr::HostError::bad_request)?;
        let when = match when {
            tr::AgentWhen::Now => When::Now,
            tr::AgentWhen::AfterTurn => When::AfterTurn,
            tr::AgentWhen::StopFirst => When::StopFirst,
        };
        let delivery = self.send_from_agent(&t.id, Queued::sent_by(sender(&from), text), when, cx);
        self.threads_gen += 1;
        cx.notify();
        Ok(tr::AgentSent {
            thread_id,
            delivery: delivery.key().to_string(),
            note: delivery.note().to_string(),
        })
    }
}
