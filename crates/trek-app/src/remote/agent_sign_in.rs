//! An agent's sign-in started from a phone (feature `agent_sign_in`): what Settings › Agents ›
//! Sign in does here, for a subscription only its maker's own app may use. The page or terminal
//! opens on this computer and the person finishes it here; the phone hears that it started, then
//! sees the agent in the snapshot once it's signed in. No code, address or token goes to a phone.

use crate::workspace::{Workspace, WorkspaceEvent};
use gpui_kit::Context;
use trek_core::detect::{Availability, DetectedAgent};
use trek_core::{AgentId, catalog, registry};
use trek_remote as tr;

/// Where an agent is put in, turned on and signed in on the computer.
const WHERE: &str = "Settings › Agents & Subscriptions";

/// The found agent a phone means by `key`: that one, or its maker's other one where only that is
/// here (Google Antigravity from the registry, for Antigravity CLI).
fn meant<'a>(agents: &'a [DetectedAgent], key: &str) -> Result<&'a DetectedAgent, String> {
    let agent = AgentId::from_key(key);
    let here = |a: &&DetectedAgent| a.availability != Availability::NotInstalled;
    let by_id = agents.iter().find(|a| a.agent == agent);
    let other = || {
        agents.iter().filter(here).find(|a| match &a.agent {
            AgentId::Acp(id) => registry::same_maker_cli(id).as_ref() == Some(&agent),
            _ => false,
        })
    };
    by_id.filter(here).or_else(other).ok_or_else(|| {
        // Its name only when it's one Trek knows: a phone's words aren't repeated.
        let name = by_id.map_or("That agent", |a| a.name.as_str());
        format!("{name} isn't installed on this computer. Add it in Trek there, in {WHERE}.")
    })
}

impl Workspace {
    /// `agent_sign_in`.
    pub(super) fn remote_agent_sign_in(
        &mut self,
        key: &str,
        cx: &mut Context<Self>,
    ) -> tr::HostResult<()> {
        let found = meant(&self.agents, key).map_err(tr::HostError::bad_request)?;
        let (agent, name) = (found.agent.clone(), found.name.clone());
        let key = agent.key();
        if self.settings.disabled_agents.contains(&key) {
            return Err(tr::HostError::conflict(format!(
                "{name} is turned off on this computer. Turn it on in Trek there, in {WHERE}."
            )));
        }
        // Signed in since the phone looked: nothing to start.
        if self.ready_agents_found().contains(&agent) {
            return Ok(());
        }
        if self.authenticating_agents.contains(&key) {
            return Err(tr::HostError::conflict(format!(
                "{name}'s sign-in is already open on this computer. Finish it there."
            )));
        }
        if matches!(agent, AgentId::Acp(_)) {
            self.authenticate_acp_agent(&key, None, cx);
            return Ok(());
        }
        let Some(setup) = catalog::agent_setup(&key) else {
            return Err(tr::HostError::bad_request(format!(
                "{name} has no sign-in to start."
            )));
        };
        cx.emit(WorkspaceEvent::RunInTerminal {
            command: setup.login.to_string(),
            cwd: None,
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(key: &str, name: &str, availability: Availability) -> DetectedAgent {
        DetectedAgent {
            agent: AgentId::from_key(key),
            name: name.into(),
            path: None,
            version: None,
            availability,
            models: Vec::new(),
            install_hint: None,
        }
    }

    #[test]
    fn a_phone_signs_in_an_agent_thats_here() {
        let agents = [
            found("claude-code", "Claude Code", Availability::NeedsLogin),
            found("acp:cursor", "Cursor", Availability::NotInstalled),
            found(
                "acp:antigravity",
                "Antigravity CLI",
                Availability::NotInstalled,
            ),
            found(
                "acp:antigravity-acp",
                "Google Antigravity",
                Availability::Ready,
            ),
        ];
        assert_eq!(meant(&agents, "claude-code").unwrap().name, "Claude Code");
        assert_eq!(
            meant(&agents, "acp:antigravity").unwrap().name,
            "Google Antigravity",
            "the one of the two that's here"
        );
        let why = meant(&agents, "acp:cursor").unwrap_err();
        assert!(
            why.starts_with("Cursor isn't installed on this computer."),
            "{why}"
        );
        let why = meant(&agents, "acp:rm -rf ~").unwrap_err();
        assert!(why.starts_with("That agent isn't installed"), "{why}");
    }
}
