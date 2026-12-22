//! What the user sends while an agent works is read within seconds, whatever the agent is waiting
//! on: an agent reads a message between its steps, and one step can be a command that runs for
//! half an hour.
//!
//! - What it waits for through Trek (another thread, a sub-agent, a page, a screen) ends at once,
//!   and tells the agent how to pick it up again (`IpcServer::user_wrote`). The work goes on.
//! - After [`STEER_GRACE`] the step it's on makes way (`Command::MakeWay`): the command goes on in
//!   the background. Trek stops nothing for it, so it's safe whatever the step is (a push, an
//!   install, a migration). Claude Code has a limit of its own: it stops a command 30 minutes
//!   after it was moved there.
//! - What can't be left running keeps the message waiting, and its row above the prompt says on
//!   what (`composer::queue`). Send now stops that step, and the turn goes on with the message
//!   (`Command::ReadNow`).
//! - Once the agent has read it (`AgentEvent::Read`) the row says so, then goes.
//!
//! An agent that never says what it has read (`trek_agents::takes_messages_mid_turn`) may have a
//! message as it's sent: it's only waited for behind what was running then.
//!
//! Only for what the user sends: another thread's agent's message is read at the next step
//! (`follow_ups`), and so is what Trek itself says.

use super::{LiveThread, Workspace};
use crate::activity::{self, ToolKind};
use gpui_kit::Context;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use trek_agents::{Command, STEER_GRACE};
use trek_core::orchestrate as orch;
use trek_core::store::{Item, ToolStatus};
use trek_i18n::{Said, said};
use trek_remote as tr;

/// How often a step that couldn't make way yet is asked again: Claude Code can't move a command
/// in its first seconds.
const AGAIN: Duration = Duration::from_secs(1);
/// How long a message that waited says it's been read.
const READ_SHOWN: Duration = Duration::from_secs(3);
/// How long Send now has to work before it can be pressed again.
const STOPPING: Duration = Duration::from_secs(10);
/// The most of a step's name a row has room for.
const STEP_CHARS: usize = 48;

/// A message the user sent into a running turn.
#[derive(Debug, Clone)]
pub struct Steer {
    text: String,
    images: usize,
    sent: Instant,
    /// The turn it was sent into (`LiveThread::turn_started`): it's read there or not at all.
    turn: Option<Instant>,
    /// The calls it waits behind, for an agent that doesn't say what it has read.
    behind: Option<Vec<String>>,
    /// It has waited past the grace: it has a row.
    shown: bool,
    /// Send now was pressed.
    now: Option<Instant>,
    read: Option<Instant>,
}

impl LiveThread {
    /// The calls running in its turn, oldest first, with their titles and details.
    fn running_calls(&self) -> Vec<(&str, &str, &str)> {
        let mut calls: Vec<_> = self
            .items
            .iter()
            .rev()
            .take_while(|i| !matches!(i, Item::TurnEnd { .. }))
            .filter_map(|i| match i {
                Item::Tool {
                    id,
                    title,
                    detail,
                    status: ToolStatus::Running,
                    ..
                } => Some((id.as_str(), title.as_str(), detail.as_str())),
                _ => None,
            })
            // A sub-agent in the background keeps its row running, and holds nothing up.
            .filter(|(id, ..)| {
                !self
                    .background
                    .iter()
                    .any(|b| b.task.call.as_deref() == Some(id))
            })
            .collect();
        calls.reverse();
        calls
    }

    /// The agent has taken in a message sent mid-turn.
    pub(super) fn steer_read(&mut self, text: &str, now: Instant) {
        let unread = |s: &Steer| s.read.is_none();
        let ix = (self.steers.iter())
            .position(|s| unread(s) && s.text == text.trim())
            .or_else(|| {
                // (A message of pictures alone has no words, which every text would hold.)
                (self.steers.iter())
                    .position(|s| unread(s) && !s.text.is_empty() && text.contains(&s.text))
            });
        let Some(ix) = ix else { return };
        match self.steers[ix].shown {
            true => self.steers[ix].read = Some(now),
            false => drop(self.steers.remove(ix)),
        }
    }

    /// A message of the user's the agent hasn't read yet.
    fn steer_unread(&self) -> bool {
        self.steers.iter().any(|s| s.read.is_none())
    }

    /// A turn begins: what was sent into the one before isn't waited for in this one. Whether
    /// any of it was unread, which Trek's waits were told and now aren't to go by.
    pub(super) fn steers_turn_begins(&mut self) -> bool {
        self._steers = None;
        let unread = self.steer_unread();
        self.steers.clear();
        unread
    }

    /// Forgets the messages sent into a turn that isn't the one running: theirs went some other
    /// way than by ending (the agent was changed under it, the thread archived), and another may
    /// have begun since. Nothing reads them now, and nothing waits on them. Whether any went.
    fn steers_of_this_turn(&mut self) -> bool {
        let turn = self.turn_started.filter(|_| self.commands.is_some());
        let before = self.steers.len();
        self.steers.retain(|s| turn.is_some() && s.turn == turn);
        self.steers.len() != before
    }
}

/// What the user knows a step by: "gh pr checks 12 --watch", "“Run the tests”", "linear
/// wait_for_issue".
fn step_name(title: &str, detail: &str) -> Said {
    let detail = detail.trim();
    match activity::tool_kind(title) {
        ToolKind::Agent => said!("steer-its-sub-agent"),
        ToolKind::Command if super::attention::is_sentence(detail) => {
            format!("“{}”", clip(detail)).into()
        }
        ToolKind::Command => {
            let line = super::attention::without_cd(detail);
            (line.lines().map(str::trim))
                .find(|l| !l.is_empty() && !l.starts_with('#'))
                .map_or_else(|| said!("steer-its-command"), |l| clip(l).into())
        }
        // Trek's own say what they did, not what they are.
        _ if activity::labelled(title) => said!("steer-its-step"),
        _ => match activity::op(title, detail, None) {
            op if op.text.is_empty() => op.verb,
            op => clip(&format!("{} {}", op.verb, op.text)).into(),
        },
    }
}

fn clip(text: &str) -> String {
    match text.chars().count() > STEP_CHARS {
        true => {
            let cut: String = text.chars().take(STEP_CHARS - 1).collect();
            format!("{}…", cut.trim_end())
        }
        false => text.to_string(),
    }
}

impl Workspace {
    /// The user's message has gone into `id`'s running turn.
    pub(super) fn steer_sent(
        &mut self,
        id: &str,
        text: &str,
        images: &[PathBuf],
        cx: &mut Context<Self>,
    ) {
        // A command of the agent's own runs as a turn of its own, after this one.
        if orch::is_wake(text) || text.starts_with('/') {
            return;
        }
        let says = self
            .thread(id)
            .is_some_and(|t| trek_agents::takes_messages_mid_turn(&t.agent));
        let Some(live) = self.live.get_mut(id) else {
            return;
        };
        let behind = (!says).then(|| {
            (live.running_calls().iter())
                .map(|(call, ..)| call.to_string())
                .collect::<Vec<_>>()
        });
        if behind.as_ref().is_some_and(Vec::is_empty) {
            return;
        }
        live.steers_of_this_turn();
        live.steers.push(Steer {
            text: text.trim().to_string(),
            images: images.len(),
            sent: cx.background_executor().now(),
            turn: live.turn_started,
            behind,
            shown: false,
            now: None,
            read: None,
        });
        live.untold = true;
        self.watch_steers(id, cx);
    }

    /// A prompt has left for `id`'s agent: Trek's own waits end now for a message the user sent
    /// into the turn. Not before, or the agent is told of one it hasn't been sent.
    pub(super) fn prompt_left(&mut self, id: &str) {
        let Some(live) = self.live.get_mut(id) else {
            return;
        };
        if std::mem::take(&mut live.untold)
            && live.steer_unread()
            && let Some(ipc) = &self.ipc
        {
            ipc.user_wrote(id, true);
        }
    }

    fn watch_steers(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(live) = self.live.get_mut(id) else {
            return;
        };
        let thread = id.to_string();
        live._steers = Some(cx.spawn(async move |this, cx| {
            loop {
                let wait = this.update(cx, |ws, cx| ws.steers_wait(&thread, cx));
                let Ok(Some(wait)) = wait else { return };
                cx.background_executor().timer(wait).await;
            }
        }));
    }

    /// Have the step `id`'s messages wait behind make way, the grace over. How long until the
    /// next look; `None`: none waits.
    fn steers_wait(&mut self, id: &str, cx: &mut Context<Self>) -> Option<Duration> {
        let now = cx.background_executor().now();
        let live = self.live.get_mut(id)?;
        let mut changed = live.steers_of_this_turn();
        if changed
            && !live.steer_unread()
            && let Some(ipc) = &self.ipc
        {
            ipc.user_wrote(id, false);
        }
        let before = live.steers.len();
        live.steers
            .retain(|s| s.read.is_none_or(|at| now.duration_since(at) < READ_SHOWN));
        changed |= live.steers.len() != before;
        for s in live.steers.iter_mut().filter(|s| !s.shown) {
            s.shown = now.duration_since(s.sent) >= STEER_GRACE;
            changed |= s.shown;
        }
        for s in &mut live.steers {
            if (s.now).is_some_and(|at| now.duration_since(at) >= STOPPING) {
                s.now = None;
                changed = true;
            }
        }
        if live.steers.is_empty() {
            live._steers = None;
        }
        let waits = live.steers.iter().any(|s| s.shown && s.read.is_none());
        // Still held back itself, behind git work: there's nothing to make way for yet.
        // Nor while the user is asked something: a call that hasn't had their yes must not be
        // moved on without it.
        if waits
            && live.held.is_empty()
            && live.permissions.is_empty()
            && let Some(tx) = &live.commands
        {
            let _ = tx.try_send(Command::MakeWay);
        }
        let next = (live.steers.iter())
            .filter(|s| !s.shown)
            .map(|s| STEER_GRACE.saturating_sub(now.duration_since(s.sent)))
            .chain((live.steers.iter().any(|s| s.shown)).then_some(AGAIN))
            .min();
        if changed {
            self.queue_changed(id, cx);
        }
        next
    }

    /// `id`'s agent has read something, or a step or its turn has ended.
    pub(super) fn steers_moved(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(live) = self.live.get_mut(id) else {
            return;
        };
        live.steers_of_this_turn();
        if !live.steers.is_empty() {
            let running: Vec<String> = (live.running_calls().iter())
                .map(|(call, ..)| call.to_string())
                .collect();
            live.steers.retain(|s| {
                (s.behind.as_ref()).is_none_or(|b| b.iter().any(|call| running.contains(call)))
            });
        }
        if !live.steer_unread()
            && let Some(ipc) = &self.ipc
        {
            ipc.user_wrote(id, false);
        }
        self.queue_changed(id, cx);
    }

    /// The messages the user sent into `id`'s running turn that have waited there, each with what
    /// it waits on, for a phone.
    pub fn steers(&self, id: &str) -> Vec<tr::Steer> {
        self.steers_saying(id, String::from)
    }

    /// `steers` for the composer: what each waits on is in the language the app shows.
    pub fn steers_shown(&self, id: &str) -> Vec<tr::Steer> {
        self.steers_saying(id, |s| s.shown().into_owned())
    }

    fn steers_saying(&self, id: &str, words: fn(Said) -> String) -> Vec<tr::Steer> {
        let Some(live) = self.live.get(id) else {
            return vec![];
        };
        if crate::machines::is_remote(id) {
            return live.machine_steers.clone();
        }
        // One of a turn that's gone is forgotten at the next look, and not shown until then.
        let shown = |s: &&Steer| s.shown && s.turn == live.turn_started;
        if !live.steers.iter().any(|s| shown(&s)) {
            return vec![];
        }
        let calls = live.running_calls();
        let step = calls.last().map(|(_, title, detail)| {
            let name = step_name(title, detail);
            match calls.len() - 1 {
                0 => name,
                more => said!("steer-steps", step = name, more = more),
            }
        });
        let asks = !live.permissions.is_empty();
        let stopping = live.stop_asked.is_some() && live.stop_asked == live.turn_started;
        (live.steers.iter())
            .filter(shown)
            .map(|s| {
                let read = s.read.is_some();
                let says = match &step {
                    _ if read => said!("steer-read"),
                    _ if asks => said!("steer-after-answer"),
                    Some(step) if s.now.is_some() => said!("steer-stopping", step = step),
                    None if s.now.is_some() => said!("steer-sending"),
                    Some(step) => said!("steer-waiting", step = step),
                    None => said!("steer-next-step"),
                };
                tr::Steer {
                    text: s.text.clone(),
                    images: s.images as u32,
                    says: words(says),
                    read,
                    send_now: !read && !asks && !stopping && s.now.is_none(),
                }
            })
            .collect()
    }

    /// Send now, on a message the agent hasn't read: the step it waits behind is stopped if it
    /// can't be left running, and the turn goes on with the message (with all of them, if several
    /// wait). Pressed again before that's had time to work (a second tap from the phone), it
    /// asks nothing more.
    pub fn steer_now(&mut self, id: &str, cx: &mut Context<Self>) -> Result<(), String> {
        if crate::machines::is_remote(id) {
            self.machine_steer_now(id, cx);
            return Ok(());
        }
        // What a turn that has gone was sent isn't this one's to read.
        self.steers_moved(id, cx);
        let now = cx.background_executor().now();
        let read = || "It's been read already.".to_string();
        let live = self.live.get_mut(id).ok_or_else(read)?;
        if !live.steer_unread() {
            return Err(read());
        }
        if !live.permissions.is_empty() {
            return Err("It's waiting for your answer first.".into());
        }
        if live.stop_asked.is_some() && live.stop_asked == live.turn_started {
            return Err("It's stopping.".into());
        }
        if !live
            .steers
            .iter()
            .any(|s| s.read.is_none() && s.now.is_none())
        {
            return Ok(());
        }
        let sent = (live.commands.as_ref()).is_some_and(|tx| tx.try_send(Command::ReadNow).is_ok());
        if !sent {
            return Err("The agent isn't there to be told. Send it again.".into());
        }
        for s in live.steers.iter_mut().filter(|s| s.read.is_none()) {
            s.now = Some(now);
        }
        self.queue_changed(id, cx);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture sent alone has no words, which are in every message: another's being read
    /// says nothing of it.
    #[test]
    fn a_picture_alone_isnt_read_because_another_message_was() {
        let mut live = LiveThread::default();
        live.steers.push(Steer {
            text: String::new(),
            images: 1,
            sent: Instant::now(),
            turn: None,
            behind: None,
            shown: true,
            now: None,
            read: None,
        });
        live.steer_read("/tmp/report.txt is the file", Instant::now());
        assert!(live.steer_unread());
        live.steer_read("", Instant::now());
        assert!(!live.steer_unread());
    }

    #[test]
    fn a_step_goes_by_the_name_the_user_knows() {
        for (title, detail, name) in [
            (
                "Run command",
                "gh pr checks 12 --watch",
                "gh pr checks 12 --watch",
            ),
            ("Run command", "cd /some/where && cargo test", "cargo test"),
            (
                "Run command",
                "\n# wait for it\nsleep 300\necho done",
                "sleep 300",
            ),
            ("Run command", "Watch the CI run", "“Watch the CI run”"),
            ("Run command", "", "its command"),
            ("Subagent", "Look for callers", "its sub-agent"),
            ("mcp__linear__wait_for_issue", "", "linear wait_for_issue"),
        ] {
            assert_eq!(step_name(title, detail), name, "{title}: {detail}");
        }
        let long = step_name("Run command", &"x".repeat(200));
        assert_eq!(long.chars().count(), STEP_CHARS);
        assert!(long.ends_with('…'));
    }

    /// A message belongs to the turn it was sent into. When that one has gone and another has
    /// begun before Trek looked again, it isn't kept for the new one.
    #[test]
    fn a_message_of_a_turn_that_went_isnt_kept_for_the_next() {
        let began = Instant::now();
        let steer = |text: &str, turn| Steer {
            text: text.into(),
            images: 0,
            sent: began,
            turn,
            behind: None,
            shown: true,
            now: None,
            read: None,
        };
        let (tx, _commands) = async_channel::unbounded();
        let mut live = LiveThread {
            commands: Some(tx),
            turn_started: Some(began),
            ..Default::default()
        };
        live.steers.push(steer("one", live.turn_started));
        assert!(!live.steers_of_this_turn());

        live.turn_started = Some(began + Duration::from_millis(1));
        live.steers.push(steer("two", live.turn_started));
        assert!(live.steers_of_this_turn());
        let left: Vec<_> = live.steers.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(left, ["two"]);

        // And with no session, or no turn, none is.
        live.commands = None;
        assert!(live.steers_of_this_turn() && live.steers.is_empty());

        // A turn that begins takes none along, and says whether Trek's waits had been told.
        assert!(!live.steers_turn_begins());
        live.steers.push(steer("three", live.turn_started));
        assert!(live.steers_turn_begins() && live.steers.is_empty());
    }
}
