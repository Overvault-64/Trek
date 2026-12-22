//! Threads another Trek's agents start and message here (Trek 0.4.84, feature `agent_threads`).
//!
//! An agent on machine A starts a thread on machine B with its `start_thread` tool, follows it as
//! any thread of B's is followed (its row, `subscribe`) and sends it more with `send_to_thread`.
//! What a phone's `new_thread` and `send` can't say is said here: who asked (an agent, not the
//! person), and that its message never answers a card the person owes. B starts the thread as one
//! of its own agents starts one (its first message from that agent, kept from Muse) and takes the
//! messages as its own `send_to_thread` does: refused while the thread waits on the person, and
//! answered with what became of it.
//!
//! B takes neither unless its user turned on "Agents may start threads here" (Settings › Phone &
//! Machines) and its agents may use Trek's thread tools at all: otherwise it refuses, saying
//! where to turn that on. A's rules that ask or refuse come with a start (`rules`) and hold for
//! that thread on B, besides B's own.

use serde::{Deserialize, Serialize};

use super::NewThreadRequest;

/// The first Trek that serves what's here. A machine on an older one is named with it ("Update
/// Trek on Studio PC: it needs Trek 0.4.84 or later…"), and nothing is started there.
pub const AGENT_THREADS_SINCE: &str = "0.4.84";

/// The agent that asks: its thread on the computer that sent the request.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AgentFrom {
    /// Its thread's id there (only told apart from other senders by it, never opened here).
    pub thread: String,
    /// Its thread's title there.
    pub title: String,
    /// The computer's name ("Studio PC").
    pub computer: String,
    /// How many levels down a chain of threads agents started the thread it starts sits, counted
    /// there (1: started by a thread the person started). The chain goes on here, under the same
    /// cap as there (`lineage::MAX_DEPTH`). Not sent with a message (0).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub depth: u32,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

impl AgentFrom {
    /// How the thread it sends to names it: "“Fix the parser” on Studio PC", the title quoted so
    /// it reads apart from the computer's name.
    pub fn label(&self) -> String {
        let title = self.title.replace(['\n', '\r'], " ");
        match (title.trim(), self.computer.trim()) {
            ("", "") => "an agent on another computer".to_string(),
            ("", computer) => format!("an agent on {computer}"),
            (title, "") => format!("“{title}”"),
            (title, computer) => format!("“{title}” on {computer}"),
        }
    }
}

/// `agent_thread`: start a thread as `new_thread` does, for an agent on the computer that asks.
/// `thread` is what a `new_thread` carries (its `study` doesn't apply, nor `images` and `files`:
/// an agent's prompt is its text). Answered with `ack {thread_id}`. Refused (`bad_request`) for
/// an agent that may not be driven by another agent here (Google's on a personal plan), a
/// `worktree` in a project that isn't a git repository (rather than run in its folder), Full
/// access while it's locked here, and a rule it can't read; and (`conflict`) while this
/// computer doesn't let other computers' agents start threads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentThreadRequest {
    #[serde(flatten)]
    pub thread: NewThreadRequest,
    /// Its title in the sidebar (else one written from the prompt).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub from: AgentFrom,
    /// The asking computer's permission rules that ask or refuse: they hold for this thread (and
    /// whatever it starts) besides this computer's own, so a command refused there is refused
    /// here too.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<AgentRule>,
}

/// A permission rule, as Settings › Permissions has it: what it looks at (`command`, `edit`,
/// `fetch`, `tool`), its pattern, and `ask` or `deny`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentRule {
    pub kind: String,
    pub pattern: String,
    pub action: String,
}

/// How an agent's message goes to a thread at work (its `send_to_thread`'s `when`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentWhen {
    /// Into the running turn.
    #[default]
    Now,
    /// Once the turn is over.
    AfterTurn,
    /// The turn is stopped, then it goes.
    StopFirst,
}

impl AgentWhen {
    pub fn key(self) -> &'static str {
        match self {
            AgentWhen::Now => "now",
            AgentWhen::AfterTurn => "after_turn",
            AgentWhen::StopFirst => "stop_first",
        }
    }
}

/// `agent_send`: a message from an agent on the computer that asks, to one of the threads here, as
/// that agent's `send_to_thread`. It never answers a card the person owes: a thread waiting on one
/// refuses it (`conflict`), as it does while a secret's card is up. Answered with `agent_sent`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSendRequest {
    pub thread_id: String,
    pub text: String,
    pub from: AgentFrom,
    #[serde(default)]
    pub when: AgentWhen,
}

/// The reply to `agent_send`: what became of the message (`joined_turn`, `waits_for_turn_end`,
/// `stopped_then_sent`, `started_turn`, `waits_for_user`, `waits_for_limit_reset`,
/// `waits_until_ready`), and the same in words for the agent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSent {
    pub thread_id: String,
    pub delivery: String,
    #[serde(default)]
    pub note: String,
}
