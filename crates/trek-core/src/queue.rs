//! Messages waiting to go to a thread's agent: behind a running turn (`LiveThread::queued` in the
//! app) or until a usage limit resets (`crate::limit::Pause`). One the user wrote is theirs to take
//! back. One another thread's agent sent (`send_to_thread`) keeps its sender, since it's handled
//! differently wherever the queue is cut short: it never turns into the user's own draft.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// The thread whose agent sent a message, and its title as it was then.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sender {
    pub thread: String,
    pub name: String,
}

/// A message waiting to go.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Queued {
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<PathBuf>,
    /// Another thread's agent sent it. `None`: the user, or Trek for them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<Sender>,
}

impl Queued {
    /// One the user wrote (or Trek wrote for them).
    pub fn new(text: impl Into<String>, images: Vec<PathBuf>) -> Queued {
        Queued {
            text: text.into(),
            images,
            from: None,
        }
    }

    /// One another thread's agent sent.
    pub fn sent_by(from: Sender, text: impl Into<String>) -> Queued {
        Queued {
            text: text.into(),
            images: vec![],
            from: Some(from),
        }
    }

    pub fn from_agent(&self) -> bool {
        self.from.is_some()
    }

    /// A command (`/compact`) only works as a message of its own.
    fn joins(&self) -> bool {
        self.from_agent() && !self.text.trim_start().starts_with('/')
    }
}

/// `queued` with what agents sent made one message, oldest first, where the first of them stood:
/// they go in one turn, not one each. The user's keep their places. Their sender is one and the
/// same: only the thread that started a thread may send there.
pub fn together(queued: Vec<Queued>) -> Vec<Queued> {
    let mut out: Vec<Queued> = Vec::with_capacity(queued.len());
    let mut at: Option<usize> = None;
    for q in queued {
        match at.filter(|_| q.joins()) {
            Some(ix) => {
                let first = &mut out[ix];
                first.text.push_str("\n\n");
                first.text.push_str(&q.text);
                first.images.extend(q.images);
            }
            None => {
                if q.joins() {
                    at = Some(out.len());
                }
                out.push(q);
            }
        }
    }
    out
}

/// Take what agents sent out of `queued`, as one message (`together`). A command of theirs stays,
/// unless it's all there is (`alone`: it may go as a message of its own).
pub fn take_from_agents(queued: &mut Vec<Queued>, alone: bool) -> Option<Queued> {
    *queued = together(std::mem::take(queued));
    let at = queued
        .iter()
        .position(|q| if alone { q.from_agent() } else { q.joins() })?;
    Some(queued.remove(at))
}

/// What the agent is told when the user's message `text` takes along `waiting`, which another
/// thread's agent sent and which hadn't gone: whose is whose, and that the user's comes last and
/// counts first. `goes_on`: `text` is Trek's word to carry on, which comes first then. The
/// transcript has both as they were sent.
pub fn with_waiting(waiting: &Queued, text: &str, goes_on: bool) -> String {
    let who = waiting
        .from
        .as_ref()
        .map(|f| format!(" “{}”", f.name.replace(['\n', '\r'], " ")))
        .unwrap_or_default();
    if goes_on {
        return format!(
            "{text}\n\n[Trek: sent here meanwhile by the agent in the thread{who}.]\n{}",
            waiting.text
        );
    }
    format!(
        "[Trek: this was sent here earlier by the agent in the thread{who}, and waited until now.]\n{}\n\n[Trek: the user's message, written after that. Where the two differ, follow this one.]\n{text}",
        waiting.text
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent(text: &str) -> Queued {
        Queued::sent_by(
            Sender {
                thread: "a".into(),
                name: "Trek dev".into(),
            },
            text,
        )
    }

    fn texts(q: &[Queued]) -> Vec<&str> {
        q.iter().map(|q| q.text.as_str()).collect()
    }

    #[test]
    fn what_agents_sent_goes_as_one_and_the_users_keep_their_places() {
        let mine = |t: &str| Queued::new(t, vec![]);
        let q = together(vec![mine("one"), agent("a"), mine("two"), agent("b")]);
        assert_eq!(texts(&q), ["one", "a\n\nb", "two"]);
        assert!(q[1].from_agent() && !q[2].from_agent());
        assert_eq!(together(q.clone()), q, "once is enough");
    }

    #[test]
    fn a_command_an_agent_sent_stays_a_message_of_its_own() {
        let mut q = vec![agent("a"), agent("/compact"), agent("b")];
        assert_eq!(texts(&together(q.clone())), ["a\n\nb", "/compact"]);
        let first = take_from_agents(&mut q, false).unwrap();
        assert_eq!(first.text, "a\n\nb");
        assert!(take_from_agents(&mut q, false).is_none());
        assert_eq!(take_from_agents(&mut q, true).unwrap().text, "/compact");
        assert!(q.is_empty());
    }

    #[test]
    fn the_users_message_comes_after_what_waited_and_says_whose_is_whose() {
        let said = with_waiting(&agent("Also the docs"), "No docs, please", false);
        let (waited, mine) = (
            said.find("Also the docs").unwrap(),
            said.find("No docs, please").unwrap(),
        );
        assert!(waited < mine && said.contains("“Trek dev”"), "{said}");
    }

    #[test]
    fn a_message_kept_by_an_older_trek_is_the_users() {
        let q: Queued = serde_json::from_str(r#"{"text":"carry on"}"#).unwrap();
        assert_eq!(q, Queued::new("carry on", vec![]));
        let kept = serde_json::to_string(&agent("a")).unwrap();
        assert_eq!(serde_json::from_str::<Queued>(&kept).unwrap(), agent("a"));
    }
}
