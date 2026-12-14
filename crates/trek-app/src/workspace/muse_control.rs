//! Muse using Trek, the workspace's part (docs/muse.md; `trek_core::bots::muse_control` and
//! `muse_link` are the rest): keeping the line to the person's Worker, and answering Muse's calls.
//!
//! Every call is taken for someone else's until shown otherwise, as Muse reads email and web
//! pages. So here, whatever the Worker let through:
//!
//! - Muse sees and works in the projects the person let it into, and no others. Threads of bots,
//!   sub-agents, side chats, other computers and no project aren't there for it.
//! - Starting a thread, messaging one, and stopping one it didn't start each put a card on that
//!   thread ([`Workspace::browser_ask_card`]), answered on this computer or the phone like any
//!   other. Only starts can be let through ahead of time, by project.
//! - Its threads are held to a bot's safe access ([`Workspace::thread_bot`]): they ask about
//!   edits and commands, and have no connections and none of Trek's tools. That's on the thread
//!   itself (`Thread::from_muse`), so it outlasts Muse.
//! - No call answers a card, a question or a plan, and none goes over one.

use super::browser_use::MUSE_PREFIX;
use super::lineage::ThreadState;
use super::resume::ResumeState;
use super::{Prefs, Workspace};
use gpui_kit::{Context, Task};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use trek_agents::{Decision, Prompt};
use trek_core::bots::access::Access;
use trek_core::bots::http::Http;
use trek_core::bots::muse_control::{
    self as control, ANSWER_WITHIN, ASK_WAIT, About, Call, Control, MAX_ANSWER, MAX_WAITING,
    MAX_WORKING, Mode, Pace, Request, State as Asked, said_by_muse,
};
use trek_core::bots::muse_says::{self as says, Doing, Kind, Place, Wait};
use trek_core::bots::{Bot, muse_link as link, reply};
use trek_core::google::{self, Driver};
use trek_core::interrupted::RESUME_MESSAGE;
use trek_core::limit::CONTINUE;
use trek_core::orchestrate::{final_answer, is_wake};
use trek_core::rewind::ends_turn;
use trek_core::settings::FollowUp;
use trek_core::store::{Item, Thread, now_ms};
use trek_core::{AgentId, HandHolding, ThreadSource};

/// What a card of Muse's says Trek always asks about.
pub const EVERY_TIME_REASON: &str = "what Muse does here";
/// And what a card in one of its threads does ([`Workspace::asks_always_for_muse`]).
pub const THREAD_REASON: &str = "what Muse's threads do";

const LOCKED: &str = "macOS needs your permission for Trek to read its keys: press Allow access.";

/// Why what the person allowed isn't done.
const CHANGED: &str = "Its agent or access changed while Muse waited.";

/// Whether card `request` asks about something of Muse's.
pub fn is_card(request: &str) -> bool {
    request.starts_with(MUSE_PREFIX)
}

/// The most starts that came to nothing told of unasked.
const UNDONE: usize = 3;
/// How much of the end of a thread that isn't in memory is read for what it said last.
const TAIL: usize = 60;

/// How often a waiting call looks whether the person has answered.
const ANSWER_TICK: Duration = Duration::from_millis(150);

/// The line, and what's in flight. Nothing here is saved.
#[derive(Default)]
pub struct MuseState {
    link: Option<link::Link>,
    _line: Option<Task<()>>,
    /// Muse's key's hash, while the line's open: what a call's own is compared with.
    key: Option<String>,
    /// How the line stands. `None`: Muse can't use Trek.
    pub state: Option<link::State>,
    pace: Pace,
    /// Calls waiting to hear what became of a request, by its id.
    waiting: HashMap<String, Vec<async_channel::Sender<()>>>,
    /// By thread, Muse's words that may go and can't yet (the agent's being updated, the history
    /// read): the request they're of, and what they may run on.
    held: HashMap<String, (String, RunsOn)>,
    /// The Test button's answer. `None` inside: under way.
    pub test: Option<Option<Result<Duration, String>>>,
}

/// What a call is answered.
type Answer = Result<String, String>;

/// A call's answer now, or once the person has answered request `.0`.
enum Said {
    Now(Answer),
    When(String, async_channel::Receiver<()>),
}

/// What a card of Muse's is for, once it's allowed.
#[derive(Clone)]
enum Act {
    Start {
        project: PathBuf,
        prompt: String,
        on: RunsOn,
    },
    Send {
        message: String,
        on: RunsOn,
    },
    /// The turn that was running when Muse asked, and no later one.
    Stop {
        turn: Option<Instant>,
    },
}

/// The agent and access a card said: when either has changed by the yes, nothing is done.
type RunsOn = (AgentId, HandHolding);

/// Trek's own words to an agent, that go on with the turn before them.
fn goes_on(text: &str) -> bool {
    [CONTINUE, RESUME_MESSAGE].contains(&text) || is_wake(text)
}

/// Whether the last turn in `items` began with Muse's words (`Workspace::muse_began`), for a
/// thread none has started in since it was opened. A turn can end with nothing to show for it, so
/// the one after it may be taken for part of it.
fn began(items: &[Item]) -> bool {
    let (mut muse, mut open) = (false, false);
    for item in items {
        match item {
            Item::User {
                text, aside: false, ..
            } => {
                muse = said_by_muse(text).is_some() || (muse && (open || goes_on(text)));
                open = true;
            }
            i if ends_turn(i) => open = false,
            _ => {}
        }
    }
    muse
}

impl Workspace {
    // ---------- the permission ----------

    /// What Muse may do, if the person ever set it up.
    pub fn muse_control(&self) -> Option<&Control> {
        self.muse_bot()?.control.as_ref()
    }

    fn muse_change(&mut self, change: impl FnOnce(&mut Control), cx: &mut Context<Self>) {
        let Some(id) = self.muse_bot().map(|b| b.id.clone()) else {
            return;
        };
        if let Some(b) = self.bot_mut(&id) {
            change(b.control.get_or_insert_default());
            self.bots_save();
            cx.notify();
        }
    }

    pub fn muse_set_mode(&mut self, mode: Mode, cx: &mut Context<Self>) {
        self.muse_change(|c| c.mode = mode, cx);
        if mode == Mode::Read {
            self.muse_recall(None, cx);
        }
    }

    pub fn muse_set_project(&mut self, project: &Path, on: bool, cx: &mut Context<Self>) {
        self.muse_change(|c| c.set_project(project, on), cx);
        if !on {
            self.muse_recall(Some(project), cx);
        }
    }

    /// What Muse asked for and hasn't got is off, in `project` or everywhere: its cards come
    /// down, and a message of its that was allowed and hasn't gone yet doesn't go.
    fn muse_recall(&mut self, project: Option<&Path>, cx: &mut Context<Self>) {
        let threads: Vec<String> = (self.threads.iter())
            .filter(|t| project.is_none_or(|p| self.project_dir(t).as_deref() == Some(p)))
            .map(|t| t.id.clone())
            .collect();
        for (thread, card) in self.muse_cards() {
            if threads.contains(&thread) {
                self.browser_withdraw(&thread, &card, cx);
            }
        }
        for id in threads {
            self.muse_unqueue(&id, cx);
            self.muse_unpause(&id, false, cx);
        }
        cx.notify();
    }

    /// Muse's words that wait in `thread` to go don't. What it asked for wasn't done then.
    fn muse_unqueue(&mut self, thread: &str, cx: &mut Context<Self>) {
        if let Some(live) = self.live.get_mut(thread) {
            live.queued.retain(|(text, _)| said_by_muse(text).is_none());
            live.left_over
                .retain(|(text, _)| said_by_muse(text).is_none());
        }
        let Some((request, _)) = self.bots.muse.held.remove(thread) else {
            return;
        };
        self.muse_settle(&request, Asked::Changed, cx);
        self.muse_drop_empty(thread, cx);
    }

    /// Muse's words just went to `thread`, as the person allowed on `on`. If they wait there,
    /// that's kept, to be looked at again when they go.
    fn muse_hold(&mut self, thread: &str, request: &str, on: RunsOn) {
        let waits = |l: &super::LiveThread| l.queued.iter().any(|q| said_by_muse(&q.0).is_some());
        if self.live.get(thread).is_some_and(waits) {
            (self.bots.muse.held).insert(thread.into(), (request.into(), on));
        }
    }

    /// What waited in `thread` goes now. Muse's doesn't, if its agent or access has changed since
    /// it was allowed: that was for what the card said.
    pub(super) fn muse_look_again(&mut self, thread: &str, cx: &mut Context<Self>) {
        let Some((_, on)) = self.bots.muse.held.get(thread) else {
            return;
        };
        let now = self.thread(thread).map(|t| self.muse_runs_on(t));
        if now.as_ref() == Some(on) {
            self.bots.muse.held.remove(thread);
            return;
        }
        let title = self.thread(thread).map(|t| t.title.clone());
        self.muse_unqueue(thread, cx);
        if let Some(id) = self.muse_bot().map(|b| b.id.clone()) {
            let text = format!(
                "Message “{}”: not done. {CHANGED}",
                title.unwrap_or_default()
            );
            self.bot_note(&id, text, true);
        }
        cx.notify();
    }

    fn muse_settle(&mut self, request: &str, state: Asked, cx: &mut Context<Self>) {
        self.muse_change(
            |c| {
                if let Some(r) = c.request_mut(request) {
                    (r.state, r.at) = (state, now_ms());
                }
            },
            cx,
        );
    }

    /// What of Muse's waits for the end of `thread`'s pause doesn't go then. With `turn`, nor
    /// does the turn of its that was paused.
    fn muse_unpause(&mut self, thread: &str, turn: bool, cx: &mut Context<Self>) {
        let Some(p) = self.pause(thread) else { return };
        let queued = p.queued.iter().any(|q| said_by_muse(&q.text).is_some());
        let offline = p.offline;
        if !queued && !(turn && (self.is_muse_thread(thread) || self.muse_began(thread))) {
            return;
        }
        self.update_pause(thread, cx, |p| {
            p.queued.retain(|q| said_by_muse(&q.text).is_none());
            // With nothing of the person's to send, it doesn't go on by itself.
            p.resume &= !p.queued.is_empty();
        });
        if offline && self.pause(thread).is_some_and(|p| !p.resume) {
            self.end_pause(thread, false, cx);
        }
    }

    /// Whether the turn `thread` is in, or was in last, began with Muse's words. What the person
    /// put into it since (an answer, a command, a word to steer it) doesn't make it theirs.
    pub(super) fn muse_began(&self, thread: &str) -> bool {
        let live = self.live.get(thread);
        if let Some(muse) = live.and_then(|l| l.muse_turn) {
            return muse;
        }
        match live.filter(|l| l.loaded) {
            Some(l) => began(&l.items[..]),
            None => (self.store.items(thread)).is_ok_and(|i: Vec<Item>| began(&i)),
        }
    }

    /// Whether Muse has written in `thread`, in this turn or one before.
    pub(super) fn muse_wrote_in(&self, thread: &str) -> bool {
        let its = |i: &Item| matches!(i, Item::User { text, .. } if said_by_muse(text).is_some());
        match self.live.get(thread).filter(|l| l.loaded) {
            Some(l) => l.items.iter().any(its),
            None => (self.store.items(thread)).is_ok_and(|i: Vec<Item>| i.iter().any(its)),
        }
    }

    /// Whether the turn `text` starts in `thread` is Muse's: its own words, Trek's to go on with a
    /// turn of its (a limit that reset, a sub-agent's answer, a quit that cut it off), or a task
    /// such a turn gives a sub-agent.
    pub(super) fn muse_begins(&self, thread: &str, text: &str) -> bool {
        let resumed =
            (self.interrupted.get(thread)).is_some_and(|o| o.state == ResumeState::Resuming);
        said_by_muse(text).is_some()
            || ((resumed || goes_on(text)) && self.muse_began(thread))
            || (self.live.get(thread)).is_some_and(|l| l.muse_turn.is_none())
                && (self.delegations.get(thread)).is_some_and(|d| self.muse_began(&d.parent))
    }

    /// Everything Muse has at work stops, and nothing of it goes on later: whatever runs in a
    /// thread it started, and in the person's a turn its words began, with what that sent out.
    fn muse_halt(&mut self, cx: &mut Context<Self>) {
        self.muse_recall(None, cx);
        // One a quit cut off isn't there to resume.
        for id in self.interrupted.keys().cloned().collect::<Vec<_>>() {
            if self.is_muse_thread(&id) || self.muse_began(&id) {
                self.forget_interrupted(&id);
            }
        }
        // Sub-agents its turns sent out stop whatever the thread has gone on to since, and what
        // they had to say isn't told there.
        let sent: Vec<String> = (self.delegations.keys())
            .filter(|id| self.muse_began(id))
            .cloned()
            .collect();
        for id in &sent {
            self.drop_task(id, cx);
        }
        let (its, told): (Vec<String>, Vec<String>) = (self.live.keys())
            .filter(|id| !sent.contains(id))
            .cloned()
            .partition(|id| self.is_muse_thread(id));
        let resume = self.resume_message();
        for id in its.iter().chain(&told) {
            let began = self.muse_began(id);
            let Some(live) = self.live.get_mut(id).filter(|_| began) else {
                continue;
            };
            // Trek's own word to go on, held until the agent can take it.
            (live.queued).retain(|(text, _)| !goes_on(text) && *text != resume);
        }
        for id in told {
            let began = self.muse_began(&id);
            let at_work = began && self.muse_busy(&id);
            let left: Vec<String> = (self.live.get(&id).iter())
                .flat_map(|l| l.background.iter().filter(|b| b.muse))
                .map(|b| b.task.id.clone())
                .collect();
            if !at_work && left.is_empty() {
                continue;
            }
            if let Some(live) = self.live.get_mut(&id).filter(|_| began) {
                live.muse_stopped = Some(Instant::now());
            }
            for task in &left {
                self.stop_background(&id, task, cx);
            }
            if at_work {
                self.interrupt(&id, cx);
            }
        }
        // Its own threads' sessions end: an agent may have a command running that it never told
        // Trek of. The next message there opens one again.
        for id in its {
            if self.live.get(&id).is_some_and(|l| l.commands.is_some()) || self.muse_busy(&id) {
                self.interrupt(&id, cx);
                self.stop_session(&id, cx);
            }
        }
        // Last, as a limit may have come with the stop.
        let paused: Vec<String> = (self.threads.iter())
            .filter(|t| t.paused.as_ref().is_some_and(|p| p.resume))
            .map(|t| t.id.clone())
            .collect();
        for id in paused {
            self.muse_unpause(&id, true, cx);
        }
    }

    pub fn muse_set_always(&mut self, project: &Path, on: bool, cx: &mut Context<Self>) {
        self.muse_change(|c| c.set_always(project, on), cx);
    }

    /// The Worker written to its folder with a key of this Trek's, and the command that deploys
    /// it. What the Copy button does.
    pub fn muse_worker(&mut self) -> Result<String, String> {
        let id = self.muse_bot().ok_or("Add Muse first.")?.id.clone();
        if control::keys_locked(&id) {
            return Err(LOCKED.into());
        }
        let said = |e: &dyn std::fmt::Display| format!("Couldn't make the Worker: {e}");
        let keys = match control::read_keys(&id) {
            Some(k) => k,
            None => {
                let k = control::Keys::new();
                control::save_keys(&id, &k).map_err(|e| said(&e))?;
                k
            }
        };
        let dir = control::worker_dir();
        control::write_worker(&dir, &keys).map_err(|e| said(&e))?;
        Ok(control::deploy_command(&dir))
    }

    /// Turn it on with the Worker at `address`. It starts as it was left: read only and no
    /// project, the first time.
    pub fn muse_on(&mut self, address: &str, cx: &mut Context<Self>) -> Result<(), String> {
        let worker = reply::check_relay(address).map_err(|_| {
            format!(
                "The address is the one wrangler printed, like {}.",
                control::ADDRESS_HINT
            )
        })?;
        self.muse_worker()?;
        let was = self.muse_control().is_some_and(|c| c.on);
        self.muse_change(
            |c| {
                c.worker = worker;
                c.on = true;
            },
            cx,
        );
        if let Some(bot) = self.muse_bot().map(|b| b.id.clone()).filter(|_| !was) {
            self.bot_note(&bot, "Turned on", false);
        }
        self.muse_connect(cx);
        Ok(())
    }

    /// Turn it off: from now no call is answered, what waits on the person is dropped, and what
    /// Muse has at work stops. The Worker is told, to take Muse's key no more.
    pub fn muse_off(&mut self, cx: &mut Context<Self>) {
        self.muse_off_noted("Turned off", cx);
    }

    /// [`Self::muse_off`], with what its Activity says of it.
    pub(crate) fn muse_off_noted(&mut self, said: &str, cx: &mut Context<Self>) {
        let was = self.muse_control().is_some_and(|c| c.on);
        self.muse_disconnect(cx);
        self.muse_change(|c| c.on = false, cx);
        if let Some(bot) = self.muse_bot().map(|b| b.id.clone()).filter(|_| was) {
            self.bot_note(&bot, said, false);
        }
    }

    /// The line closed, its cards down, and the Worker told.
    fn muse_disconnect(&mut self, cx: &mut Context<Self>) {
        let Some(bot) = self.muse_bot() else { return };
        let keys = control::read_keys(&bot.id);
        let worker = (bot.control.as_ref()).map(|c| c.worker.clone());
        self.muse_hang_up();
        self.bots.muse.pace = Pace::default();
        self.muse_drop_waiting(cx);
        self.muse_halt(cx);
        if let (Some(keys), Some(worker)) = (keys, worker.filter(|w| !w.is_empty())) {
            trek_core::runtime().spawn(async move {
                if !link::turn_off(Http::shared(), &worker, &keys).await {
                    tracing::info!("muse: the Worker wasn't told it's off (Trek has stopped)");
                }
            });
        }
    }

    fn muse_hang_up(&mut self) {
        let muse = &mut self.bots.muse;
        (muse.link, muse._line, muse.key) = (None, None, None);
        (muse.state, muse.test) = (None, None);
    }

    /// Both keys replaced: Muse's old one is refused from now, and Trek's goes as soon as the
    /// Worker has the new one. Whoever had the old one may have asked for what's waiting and
    /// what's running, so that stops as on Turn off.
    pub fn muse_replace_keys(&mut self, cx: &mut Context<Self>) -> Result<(), String> {
        let id = self.muse_bot().ok_or("Add Muse first.")?.id.clone();
        if control::keys_locked(&id) {
            return Err(LOCKED.into());
        }
        let mut keys = control::read_keys(&id).unwrap_or_default();
        keys.replace();
        control::save_keys(&id, &keys).map_err(|e| format!("Couldn't replace the keys: {e}"))?;
        // Deployed again from the folder, the Worker takes the new one too.
        let _ = control::write_worker(&control::worker_dir(), &keys);
        self.bot_note(&id, "Replaced Muse's key", false);
        self.muse_drop_waiting(cx);
        self.muse_halt(cx);
        self.muse_connect(cx);
        cx.notify();
        Ok(())
    }

    /// What the person has to put right before Muse reaches Trek again, for its row in the list.
    pub fn muse_trouble(&self, bot: &Bot) -> Option<&'static str> {
        let on = bot.control.as_ref().is_some_and(|c| c.on);
        match &self.bots.muse.state {
            Some(
                link::State::Refused
                | link::State::Locked
                | link::State::NotThere
                | link::State::Replaced,
            ) if on => Some("Can't reach Trek"),
            _ => None,
        }
    }

    /// Let macOS ask the person for the keys an earlier build of Trek saved, and connect.
    pub fn muse_unlock(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.muse_bot().map(|b| b.id.clone()) else {
            return;
        };
        let asked = cx
            .background_executor()
            .spawn(async move { control::unlock_keys(&id) });
        cx.spawn(async move |this, cx| {
            if asked.await {
                let _ = this.update(cx, |ws, cx| ws.muse_connect(cx));
            }
        })
        .detach();
    }

    /// Muse's key, to paste in its secure prompt.
    pub fn muse_key(&self) -> Option<String> {
        Some(control::read_keys(&self.muse_bot()?.id)?.muse)
    }

    /// Muse was removed: so is everything it could use Trek with.
    pub(super) fn muse_forget(&mut self, bot: &str, cx: &mut Context<Self>) {
        if self.muse_bot().is_none_or(|b| b.id != bot) {
            return;
        }
        self.muse_disconnect(cx);
        control::delete_keys(bot);
        let _ = std::fs::remove_dir_all(control::worker_dir());
    }

    // ---------- the line ----------

    /// At Trek's start: what waited on the person when it quit is dropped, and the line opened
    /// if it's on.
    pub(super) fn muse_begin(&mut self, cx: &mut Context<Self>) {
        if self.muse_control().is_some() {
            self.muse_drop_waiting(cx);
            self.muse_connect(cx);
        }
    }

    /// Nothing waits on the person any more: each card is taken down, whoever waited on it hears,
    /// and a thread made for one goes, as there's nothing in it.
    fn muse_drop_waiting(&mut self, cx: &mut Context<Self>) {
        let mut threads = vec![];
        if self.muse_control().is_some_and(|c| c.waiting() > 0) {
            self.muse_change(
                |c| {
                    for r in &mut c.requests {
                        if r.state == Asked::Waiting {
                            (r.state, r.at) = (Asked::Dropped, now_ms());
                            threads.push(r.about.thread.clone());
                        }
                    }
                },
                cx,
            );
        }
        for (thread, request) in self.muse_cards() {
            self.browser_withdraw(&thread, &request, cx);
        }
        for thread in threads {
            let title = self.thread(&thread).map(|t| t.title.clone());
            if let Some((bot, title)) = self.muse_bot().map(|b| b.id.clone()).zip(title) {
                self.bot_note(&bot, format!("“{title}”: not answered"), false);
            }
            self.muse_drop_empty(&thread, cx);
        }
        for w in self.bots.muse.waiting.drain().flat_map(|(_, w)| w) {
            let _ = w.try_send(());
        }
    }

    /// Open the line, or open it again with what's set now. Off: closed.
    fn muse_connect(&mut self, cx: &mut Context<Self>) {
        self.muse_hang_up();
        let Some(bot) = self.muse_bot() else { return };
        let Some(worker) = (bot.control.as_ref())
            .filter(|c| c.on)
            .map(|c| c.worker.clone())
        else {
            return;
        };
        let Some(keys) = control::read_keys(&bot.id) else {
            // None at all: it's deployed again, with the new ones that makes.
            self.bots.muse.state = Some(match control::keys_locked(&bot.id) {
                true => link::State::Locked,
                false => link::State::Refused,
            });
            cx.notify();
            return;
        };
        self.bots.muse.key = Some(keys.muse_hash());
        let (line, events) = link::open(worker, keys);
        self.bots.muse.link = Some(line);
        self.bots.muse.state = Some(link::State::Connecting);
        self.bots.muse._line = Some(cx.spawn(async move |this, cx| {
            while let Ok(event) = events.recv().await {
                if this.update(cx, |ws, cx| ws.muse_event(event, cx)).is_err() {
                    return;
                }
            }
        }));
        cx.notify();
    }

    fn muse_event(&mut self, event: link::Event, cx: &mut Context<Self>) {
        match event {
            link::Event::State(s) => {
                // A try after a failure doesn't take the reason off the page.
                let again = s == link::State::Connecting
                    && !matches!(self.bots.muse.state, None | Some(link::State::Connected));
                if !again && self.bots.muse.state.as_ref() != Some(&s) {
                    self.bots.muse.state = Some(s);
                    cx.notify();
                }
            }
            link::Event::KeysTaken => {
                let Some(id) = self.muse_bot().map(|b| b.id.clone()) else {
                    return;
                };
                if let Some(mut keys) = control::read_keys(&id) {
                    keys.taken();
                    if let Err(e) = control::save_keys(&id, &keys) {
                        tracing::warn!("muse: couldn't save the Worker's key: {e:#}");
                    }
                }
            }
            link::Event::Call(call) => self.muse_call(call, cx),
        }
    }

    /// The whole way tried, as Muse would: its key, the Worker, this Trek, and back.
    pub fn muse_test(&mut self, cx: &mut Context<Self>) {
        let Some((worker, key)) = self
            .muse_control()
            .filter(|c| c.on)
            .map(|c| c.worker.clone())
            .zip(self.muse_key())
        else {
            return;
        };
        self.bots.muse.test = Some(None);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let said = link::test(Http::shared(), &worker, &key).await;
            let _ = this.update(cx, |ws, cx| {
                // Turned off meanwhile, there's nothing to say.
                if ws.bots.muse.test.is_some() {
                    ws.bots.muse.test = Some(Some(said));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    // ---------- calls ----------

    /// Answer one of Muse's calls: now, or when the person has, if that's soon.
    pub fn muse_call(&mut self, call: link::Call, cx: &mut Context<Self>) {
        let link::Call {
            key,
            tool,
            args,
            answer,
        } = call;
        let (request, rx) = match self.muse_answer(&key, &tool, &args, cx) {
            Said::Now(Ok(text)) => return answer.send(text, false),
            Said::Now(Err(why)) => return answer.send(why, true),
            Said::When(request, rx) => (request, rx),
        };
        cx.spawn(async move |this, cx| {
            // The word itself comes as the sender's going, so anything but "not yet" ends it.
            let since = Instant::now();
            for _ in 0..ANSWER_WITHIN.as_millis() / ANSWER_TICK.as_millis() {
                if since.elapsed() >= ANSWER_WITHIN
                    || !matches!(rx.try_recv(), Err(async_channel::TryRecvError::Empty))
                {
                    break;
                }
                cx.background_executor().timer(ANSWER_TICK).await;
            }
            let said = this.update(cx, |ws, _| ws.muse_outcome(&request));
            match said.unwrap_or_else(|_| Err("Trek is closing.".into())) {
                Ok(text) => answer.send(text, false),
                Err(why) => answer.send(why, true),
            }
        })
        .detach();
    }

    /// One call, checked here whatever the Worker checked, noted, and answered.
    fn muse_answer(&mut self, key: &str, tool: &str, args: &Value, cx: &mut Context<Self>) -> Said {
        let Some(id) = self.muse_bot().map(|b| b.id.clone()) else {
            return Said::Now(Err("Muse isn't in Trek any more.".into()));
        };
        let on = self.muse_control().is_some_and(|c| c.on);
        let known = |k: &String| control::same(key, k);
        if !on || !self.bots.muse.key.as_ref().is_some_and(known) {
            self.muse_note_once(
                &id,
                "Refused a call with a key Trek doesn't take any more",
                cx,
            );
            return Said::Now(Err("Trek doesn't take this key any more.".into()));
        }
        if let Err(why) = self.bots.muse.pace.call(now_ms()) {
            self.muse_note_once(&id, "Refused: too many calls in a minute", cx);
            return Said::Now(Err(why));
        }
        let call = match Call::parse(tool, args) {
            Ok(c) => c,
            Err(why) => {
                // Why names what the call had in it, which is anyone's words.
                self.muse_note_once(&id, "Refused a call Trek couldn't read", cx);
                return Said::Now(Err(why));
            }
        };
        // Asked before, under the same request id: nothing new comes of it.
        let again = call.request().is_some_and(|r| {
            self.muse_control()
                .is_some_and(|c| matches!(c.earlier(r, &call.what()), Ok(Some(_))))
        });
        let said = self.muse_do(&call, cx);
        // What it came to, by what it's about; a card's answer is noted when it's given. A read,
        // a retry or a refusal is minor: however many there are, what was done stays in sight.
        let (label, about) = (call.label(), self.muse_about(&call));
        let (text, failed) = match &said {
            Said::Now(_) if again => (format!("{label}{about}: asked again"), false),
            Said::Now(Ok(_)) => (format!("{label}{about}: allowed"), false),
            Said::Now(Err(why)) => (format!("{label}{about}: refused. {why}"), true),
            Said::When(..) => (format!("{label}{about}: waiting for you"), false),
        };
        match call.request().is_none() || again || failed {
            true => self.bot_note_minor(&id, text, failed),
            false => self.bot_note(&id, text, failed),
        }
        cx.notify();
        said
    }

    /// Note a refusal once, not for each of a flood.
    fn muse_note_once(&mut self, id: &str, text: &str, cx: &mut Context<Self>) {
        let last = self.bots.log(id).and_then(|l| l.activity.last());
        if last.is_none_or(|l| l.text != text) {
            self.bot_note_minor(id, text, true);
            cx.notify();
        }
    }

    /// The thread or project a call is about, as the Activity names it: only one Muse may see.
    fn muse_about(&self, call: &Call) -> String {
        let named = match call {
            Call::ReadThread { thread } | Call::Send { thread, .. } | Call::Stop { thread, .. } => {
                (self.muse_thread(thread).ok()).map(|(t, _)| t.title.clone())
            }
            // Where, and not the thread, which goes by its own title once it's answered.
            Call::Start { project, .. } => {
                let project = self.muse_project(project).ok();
                return project
                    .map(|p| format!(" in “{}”", p.0))
                    .unwrap_or_default();
            }
            _ => None,
        };
        named.map(|n| format!(" “{n}”")).unwrap_or_default()
    }

    fn muse_do(&mut self, call: &Call, cx: &mut Context<Self>) -> Said {
        let (Some(request), what) = (call.request(), call.what()) else {
            return match call {
                Call::ListProjects => {
                    let place = self.muse_place(false);
                    Said::Now(Ok(says::projects(&self.muse_names(), place.computer)))
                }
                Call::ListThreads { project, find } => {
                    Said::Now(self.muse_list(project.as_deref(), find.as_deref()))
                }
                Call::ReadThread { thread } => Said::Now(self.muse_read(thread)),
                _ => Said::Now(Ok(says::needs(&self.muse_threads(None), now_ms()))),
            };
        };
        if self.muse_control().is_none_or(|c| c.mode != Mode::Start) {
            return Said::Now(Err(format!(
                "Muse may only read here, so nothing was done. That's changed in Trek on the {}: Bots, Muse, Settings.",
                self.muse_place(false).computer
            )));
        }
        // A retry gets what became of the first, or waits for it again.
        let earlier = self.muse_control().map(|c| c.earlier(request, &what));
        match earlier {
            Some(Err(why)) => return Said::Now(Err(why)),
            Some(Ok(Some(r))) => {
                return match r.state {
                    Asked::Waiting => self.muse_wait(request),
                    _ => Said::Now(self.muse_outcome(request)),
                };
            }
            _ => {}
        }
        let done = match call {
            Call::Start {
                project, prompt, ..
            } => self.muse_start(project, prompt, request, &what, cx),
            Call::Send {
                thread, message, ..
            } => self.muse_send(thread, message, request, &what, cx),
            Call::Stop { thread, .. } => self.muse_stop(thread, request, &what, cx),
            _ => Err("Trek has no such tool.".into()),
        };
        match done {
            Err(why) => Said::Now(Err(why)),
            Ok(Asked::Waiting) => self.muse_wait(request),
            Ok(_) => Said::Now(self.muse_outcome(request)),
        }
    }

    /// Hear when request `id` is answered.
    fn muse_wait(&mut self, id: &str) -> Said {
        let (tx, rx) = async_channel::bounded(1);
        let waiting = self.bots.muse.waiting.entry(id.to_string()).or_default();
        waiting.retain(|w| !w.is_closed());
        waiting.push(tx);
        Said::When(id.to_string(), rx)
    }

    /// What became of request `id`, for Muse.
    fn muse_outcome(&self, id: &str) -> Answer {
        let found = self.muse_control().and_then(|c| {
            let id = control::digest(id);
            c.requests.iter().find(|r| r.is(&id))
        });
        let Some(r) = found else {
            return Err("Trek no longer has that request.".into());
        };
        let thread = (self.muse_thread(&r.about.thread).ok()).map(|(t, p)| self.muse_told(t, &p));
        Ok(says::outcome(
            &self.muse_asked(r),
            thread.as_ref(),
            self.muse_place(true),
            self.muse_place(false),
            now_ms(),
        ))
    }

    // ---------- what Muse sees ----------

    /// The projects Muse is let into that Trek still has: name and folder.
    fn muse_projects(&self) -> Vec<(String, PathBuf)> {
        let Some(c) = self.muse_control() else {
            return vec![];
        };
        self.workspace_projects()
            .into_iter()
            .filter(|p| c.allows(&p.path))
            .map(|p| (p.name.clone(), p.path.clone()))
            .collect()
    }

    /// Their names and ids.
    fn muse_names(&self) -> Vec<(String, String)> {
        (self.muse_projects().into_iter())
            .map(|(name, path)| (name, control::project_id(&path)))
            .collect()
    }

    /// The shared project called `wanted`, or with that id.
    fn muse_project(&self, wanted: &str) -> Result<(String, PathBuf), String> {
        let computer = self.muse_place(false).computer;
        let at = says::pick_project(&self.muse_names(), wanted, computer)?;
        Ok(self.muse_projects().swap_remove(at))
    }

    /// Where the person answers what waits for them: here, and on an iPhone or iPad that's paired
    /// while this computer takes calls from one. A card of Muse's (`its`) only one that shows it
    /// whole can allow, so an older app isn't named for that.
    fn muse_place(&self, its: bool) -> Place {
        let names: Vec<&str> = (self.remote.iter())
            .flat_map(|r| &r.devices)
            .filter(|d| d.platform.as_deref() == Some("ios"))
            .filter(|d| !its || d.can(trek_remote::can::ALLOW_MUSE))
            .map(|d| d.name.as_str())
            .collect();
        let pad = |n: &&str| n.contains("iPad");
        Place {
            phone: match names.is_empty() {
                true => None,
                false if names.iter().all(pad) => Some("iPad"),
                false => Some("iPhone"),
            },
            computer: trek_words::words()
                .this_computer
                .trim_start_matches("this "),
        }
    }

    /// Whether `t` isn't Muse's to know of, in a project it's let into or not. What's made from
    /// it (a fork, a handoff, a thread its agent starts) has what's in it, and isn't either.
    pub(super) fn kept_from_muse(&self, t: &Thread) -> bool {
        t.kept_from_muse
            || t.parent_id.is_some()
            || t.side_of.is_some()
            || t.editor_chat
            // Another app's thread is the person's and that app's, gone on with here or not.
            || t.source != ThreadSource::Trek
            || t.imported_title.is_some()
            || crate::machines::is_remote(&t.id)
            || self.bot_of_thread(&t.id).is_some()
    }

    /// The project of `t`, if `t` is a thread Muse may know of.
    fn muse_sees(&self, t: &Thread, projects: &[(String, PathBuf)]) -> Option<(String, PathBuf)> {
        if t.archived_at.is_some() || self.kept_from_muse(t) {
            return None;
        }
        let dir = self.project_dir(t)?;
        projects.iter().find(|(_, path)| *path == dir).cloned()
    }

    /// Thread `id` and its project's name, if Muse may know of it. Any other is said the same of,
    /// there or not.
    fn muse_thread(&self, id: &str) -> Result<(&Thread, String), String> {
        let projects = self.muse_projects();
        self.thread(id)
            .and_then(|t| Some((t, self.muse_sees(t, &projects)?.0)))
            .ok_or_else(|| "There's no such thread in the projects shared with Muse.".to_string())
    }

    /// Request `r` as Muse is told of it.
    fn muse_asked(&self, r: &Request) -> says::Asked {
        let About {
            kind,
            title,
            project,
            ..
        } = &r.about;
        let known = (self.workspace_projects().into_iter()).find(|p| p.path == *project);
        let folder = project.file_name().unwrap_or_default();
        says::Asked {
            kind: *kind,
            state: r.state,
            at: r.at,
            title: title.clone(),
            project: known.map_or_else(|| folder.to_string_lossy().into(), |p| p.name.clone()),
        }
    }

    /// Thread `t` as Muse is told of it, without its agent's words.
    fn muse_told(&self, t: &Thread, project: &str) -> says::Thread {
        let now = now_ms();
        let last = self.muse_control().and_then(|c| c.last_of(&t.id));
        // Its card has just been answered, and what comes of that is a moment away.
        let asked = last
            .filter(|r| r.state == Asked::Waiting)
            .map(|r| r.about.kind);
        let doing = match self.thread_state(&t.id) {
            ThreadState::Finished if asked.is_some() => Doing::Waits {
                what: Wait::Muse(asked.unwrap_or_default()),
                place: self.muse_place(true),
            },
            ThreadState::NeedsApproval => {
                let what = self.muse_waits_for(&t.id);
                let its = matches!(what, Wait::Muse(_));
                Doing::Waits {
                    what,
                    place: self.muse_place(its),
                }
            }
            ThreadState::Working => Doing::Works {
                since: (self.live.get(&t.id).and_then(|l| l.turn_started))
                    .map(|at| now - at.elapsed().as_millis() as i64),
            },
            ThreadState::Paused => Doing::Paused,
            ThreadState::Finished => Doing::Finished { at: t.updated_at },
            ThreadState::Failed => Doing::Failed { at: t.updated_at },
        };
        // A start that came to nothing left no thread, or one the person went on with.
        let undone = last
            .filter(|r| r.about.kind != Kind::Start && Self::muse_undone_lately(r, now))
            .map(|r| self.muse_asked(r));
        says::Thread {
            id: t.id.clone(),
            title: t.title.clone(),
            project: project.to_string(),
            doing,
            says: None,
            undone,
        }
    }

    fn muse_undone_lately(r: &Request, now: i64) -> bool {
        !matches!(r.state, Asked::Waiting | Asked::Done) && now - r.at < says::ASKED_LATELY_MS
    }

    /// What the person has to do in `thread`, which waits for them.
    fn muse_waits_for(&self, thread: &str) -> Wait {
        let Some(card) = (self.live.get(thread)).and_then(|l| l.permissions.first()) else {
            return Wait::Answer;
        };
        if is_card(&card.request_id) {
            let asked = self.muse_control().and_then(|c| c.last_of(thread));
            return Wait::Muse(asked.map(|r| r.about.kind).unwrap_or_default());
        }
        match &card.prompt {
            Some(Prompt::Questions(_)) => Wait::Question,
            Some(Prompt::Plan(_)) => Wait::Plan,
            Some(Prompt::Secret { .. }) => Wait::Secret,
            None => Wait::Approval(
                (card.call.as_ref()).and_then(|call| control::approval_for(call, &card.detail)),
            ),
        }
    }

    /// What `thread`'s agent said last, and when its last turn ended. One at work is in memory, and
    /// may have said it hundreds of steps ago. Another is read from its end only, however long it
    /// is: its answer is there.
    fn muse_last_words(&self, thread: &str) -> (Option<String>, Option<i64>) {
        let end = |items: &[Item]| {
            let at = items.iter().rev().find_map(|i| match i {
                Item::TurnEnd { at, .. } => Some(*at),
                _ => None,
            });
            (final_answer(items, None), at)
        };
        match self.live.get(thread).filter(|l| l.loaded) {
            Some(l) => end(&l.items[..]),
            None => end(&self.store.last_items(thread, TAIL).unwrap_or_default()),
        }
    }

    /// The threads Muse may know of, latest first: all of them, or `project`'s.
    fn muse_threads(&self, project: Option<&Path>) -> Vec<says::Thread> {
        let mut projects = self.muse_projects();
        projects.retain(|(_, path)| project.is_none_or(|p| p == path));
        let mut seen: Vec<(&Thread, String)> = (self.threads.iter())
            .filter_map(|t| Some((t, self.muse_sees(t, &projects)?.0)))
            .collect();
        seen.sort_by_key(|(t, _)| std::cmp::Reverse(t.updated_at));
        (seen.iter())
            .map(|(t, project)| self.muse_told(t, project))
            .collect()
    }

    /// What the agents are doing, in one project or in all of them; or those with `find` in the
    /// title.
    fn muse_list(&self, project: Option<&str>, find: Option<&str>) -> Answer {
        if self.muse_projects().is_empty() {
            return Ok(says::projects(&[], self.muse_place(false).computer));
        }
        let project = match project {
            Some(p) => Some(self.muse_project(p)?.1),
            None => None,
        };
        let now = now_ms();
        let mut threads = self.muse_threads(project.as_deref());
        if let Some(find) = find {
            let words = find.to_lowercase();
            threads.retain(|t| {
                let title = t.title.to_lowercase();
                words.split_whitespace().all(|w| title.contains(w))
            });
        }
        // Only those listed are read for what they said.
        let most = find.map_or(says::MAX_LATELY, |_| says::MAX_FOUND);
        let (mut working, mut others) = (0, 0);
        for t in &mut threads {
            let (nth, most) = match t.doing {
                Doing::Waits { .. } => continue,
                Doing::Works { .. } => (&mut working, says::MAX_BUSY),
                _ => (&mut others, most),
            };
            *nth += 1;
            if *nth <= most {
                let (words, ended) = self.muse_last_words(&t.id);
                t.says = words;
                if let (Doing::Finished { at }, Some(ended)) = (&mut t.doing, ended) {
                    *at = ended;
                }
            }
        }
        // What it asked to start and left no thread, newest first.
        let undone: Vec<says::Asked> = (self.muse_control().into_iter())
            .flat_map(|c| c.requests.iter().rev().map(move |r| (c, r)))
            .filter(|(c, r)| c.allows(&r.about.project) && Self::muse_undone_lately(r, now))
            .filter(|(_, r)| project.as_ref().is_none_or(|p| *p == r.about.project))
            .filter(|(_, r)| r.about.kind == Kind::Start && self.thread(&r.about.thread).is_none())
            .take(UNDONE)
            .map(|(_, r)| self.muse_asked(r))
            .collect();
        Ok(says::threads(&threads, &undone, find, now))
    }

    fn muse_read(&self, id: &str) -> Answer {
        let (t, project) = match self.muse_thread(id) {
            Ok(found) => found,
            // One it asked to start and the person didn't let begin: that's what became of it.
            Err(why) => {
                let asked = (self.muse_control())
                    .and_then(|c| c.last_of(id).filter(|r| c.allows(&r.about.project)))
                    .filter(|r| !matches!(r.state, Asked::Waiting | Asked::Done));
                let place = self.muse_place(true);
                return asked
                    .map(|r| says::outcome(&self.muse_asked(r), None, place, place, now_ms()))
                    .ok_or(why);
            }
        };
        let mut told = self.muse_told(t, &project);
        let (_, ended) = self.muse_last_words(id);
        if let (Doing::Finished { at }, Some(ended)) = (&mut told.doing, ended) {
            *at = ended;
        }
        // What went wrong may name an account or a plan: that's between Trek and the person.
        let answer = match told.doing {
            Doing::Failed { .. } => None,
            _ => self.thread_answer(id),
        };
        let answer = answer.map(|a| control::for_muse(&a, MAX_ANSWER));
        Ok(says::thread(&told, answer.as_deref(), now_ms()))
    }

    // ---------- what Muse asks to have done ----------

    /// Whether `thread` is one Muse started, or was made from one: it's held to a bot's safe
    /// access.
    pub fn is_muse_thread(&self, thread: &str) -> bool {
        self.thread(thread).is_some_and(|t| t.from_muse)
    }

    /// The level `thread` may run at when `level` is picked for it, however it's picked: one Muse
    /// started stays at asking first.
    pub(super) fn level_for(&self, thread: Option<&str>, level: HandHolding) -> HandHolding {
        match thread.is_some_and(|t| self.is_muse_thread(t)) {
            true => Access::safe().level(),
            false => level,
        }
    }

    /// Whether `thread` is one of Muse's whose agent asks about everything it asks about again,
    /// whatever it was told for the session or by a rule: Claude Code, told to
    /// (`trek_agents::BotSession::outside`).
    pub(super) fn asks_always_for_muse(&self, thread: &str) -> bool {
        self.is_muse_thread(thread)
            && (self.thread(thread)).is_some_and(|t| t.agent == AgentId::ClaudeCode)
    }

    /// Why `thread`, when it's a bot's or one Muse started, can't move to `agent`: one that
    /// wouldn't keep to what it was given.
    pub(super) fn held_from(&self, thread: &str, agent: &AgentId) -> Option<String> {
        self.thread_bot(thread)?;
        let t = self.thread(thread).filter(|t| t.agent != *agent)?;
        Self::bot_refusal(agent, t.cwd.as_deref())
    }

    /// Whether Trek hears of every file `agent` opens outside its project. Codex's sandbox keeps
    /// it from writing, not from reading: a start on it is always for the person to allow.
    fn muse_reads_held(agent: &AgentId) -> bool {
        matches!(agent, AgentId::ClaudeCode | AgentId::Direct(_))
    }

    /// What a thread of Muse's runs on: the composer's agent, or the first that's ready and
    /// keeps to what it's given, as bots run.
    fn muse_prefs(&self, project: &Path) -> Result<Prefs, String> {
        let mut prefs = self.draft_prefs.clone();
        let fits = |a: &AgentId| {
            google::check(a, Some(project), Driver::StartThread)
                .err()
                .or_else(|| Self::bot_refusal(a, Some(project)))
        };
        if let Some(why) = fits(&prefs.agent) {
            let other = (self.ready_agents_found().into_iter()).find(|a| fits(a).is_none());
            prefs.agent = other.ok_or(why)?;
            prefs.model = None;
        }
        prefs.worktree = false;
        prefs.plan = false;
        prefs.hand_holding = Access::safe().level();
        Ok(prefs)
    }

    /// Start a thread in `project`: made now, with a card on it that says the whole prompt, and
    /// begun when the person allows it (or at once, where they let Muse start).
    fn muse_start(
        &mut self,
        project: &str,
        prompt: &str,
        request: &str,
        what: &str,
        cx: &mut Context<Self>,
    ) -> Result<Asked, String> {
        let (name, path) = self.muse_project(project)?;
        self.muse_room()?;
        self.bots.muse.pace.may_ask(now_ms())?;
        // Those waiting for a yes count, to begin or to go on, as all of them could at once, and
        // those that go on by themselves when a limit resets.
        let at_work = (self.threads.iter())
            .filter(|t| t.from_muse && t.side_of.is_none())
            .filter(|t| {
                self.muse_busy(&t.id)
                    || self.thread_state(&t.id) == ThreadState::NeedsApproval
                    || t.paused.as_ref().is_some_and(|p| p.resume)
            })
            .count();
        if at_work >= MAX_WORKING {
            return Err(format!(
                "Nothing was started: {at_work} threads from Muse are still working or waiting for an answer, the most Trek allows at once."
            ));
        }
        let prefs = self.muse_prefs(&path)?;
        let free = Self::muse_reads_held(&prefs.agent)
            && self.muse_control().is_some_and(|c| c.starts_freely(&path));
        let on = (prefs.agent.clone(), prefs.hand_holding);
        self.bots.muse.pace.start(now_ms())?;
        // As any thread's, so it's named the same way once its agent has answered.
        let title = trek_core::import_title(prompt);
        let thread = self
            .make_thread(
                Some(path.clone()),
                prefs,
                prompt,
                false,
                |t| {
                    t.title = title.clone();
                    // Before anything of it runs: this is what holds it to the safe access.
                    t.from_muse = true;
                },
                cx,
            )
            .map_err(|_| "Trek couldn't make the thread.".to_string())?;
        let state = if free { Asked::Done } else { Asked::Waiting };
        let about = About {
            kind: Kind::Start,
            thread: thread.clone(),
            title,
            project: path.clone(),
        };
        self.muse_keep(request, what, about, state, cx);
        if free {
            self.send_to(&thread, control::from_muse(prompt), vec![], cx);
            self.muse_hold(&thread, request, on);
        } else {
            self.muse_ask(
                &thread,
                "Muse wants to start this thread",
                format!(
                    "Project: {name}\nAgent: {}\nAccess: {}\n\n{prompt}",
                    on.0.display_name(),
                    on.1.label(),
                ),
                request,
                Act::Start {
                    project: path,
                    prompt: prompt.into(),
                    on,
                },
                cx,
            );
        }
        Ok(state)
    }

    /// Send `message` to a thread of the person's or of Muse's own: always asked about.
    fn muse_send(
        &mut self,
        id: &str,
        message: &str,
        request: &str,
        what: &str,
        cx: &mut Context<Self>,
    ) -> Result<Asked, String> {
        let (t, project) = self.muse_thread(id)?;
        let t = t.clone();
        (self.muse_can_message(&t)).map_err(|why| format!("Nothing was sent. {why}"))?;
        self.muse_room()?;
        self.bots.muse.pace.may_ask(now_ms())?;
        self.bots.muse.pace.message(now_ms())?;
        // What the agent may do with it unasked is part of what's being allowed.
        let on = self.muse_runs_on(&t);
        let detail = format!(
            "Thread: {}\nProject: {}\nAgent: {}\nAccess: {}\n\n{message}",
            t.title,
            project,
            on.0.display_name(),
            on.1.label(),
        );
        let about = self.muse_concerning(Kind::Message, &t);
        self.muse_keep(request, what, about, Asked::Waiting, cx);
        let act = Act::Send {
            message: message.into(),
            on,
        };
        self.muse_ask(
            id,
            "Muse wants to send this message",
            detail,
            request,
            act,
            cx,
        );
        Ok(Asked::Waiting)
    }

    /// The agent and access a message to `t` would run on and at now. A switch the person has
    /// picked there waits for a message of their own.
    fn muse_runs_on(&self, t: &Thread) -> RunsOn {
        let level = self.level_for(Some(&t.id), t.hand_holding);
        (t.agent.clone(), level)
    }

    /// Why `t` can't be sent a message now.
    fn muse_can_message(&self, t: &Thread) -> Result<(), String> {
        google::check(&t.agent, t.cwd.as_deref(), Driver::SendToThread)?;
        if t.from_muse
            && let Some(why) = Self::bot_refusal(&t.agent, t.cwd.as_deref())
        {
            return Err(why);
        }
        if super::worktree_missing(t) {
            return Err("That thread's folder is gone, so it can't go on.".into());
        }
        if self.thread_state(&t.id) == ThreadState::NeedsApproval {
            let its = matches!(self.muse_waits_for(&t.id), Wait::Muse(_));
            let place = self.muse_place(its);
            return Err(format!("That thread waits for an answer first, {place}."));
        }
        // Held till it's done, it would run later, on a thread the person sees doing something
        // else by then.
        if self.muse_busy(&t.id) {
            return Err(
                "That thread is still working. It takes a message once it has finished.".into(),
            );
        }
        // So it would on one that's paused: hours later, when the limit resets.
        if t.paused.is_some() {
            return Err("That thread is paused, and goes on from Trek.".into());
        }
        Ok(())
    }

    /// Stop a thread's turn: Muse's own at once, the person's when they say so.
    fn muse_stop(
        &mut self,
        id: &str,
        request: &str,
        what: &str,
        cx: &mut Context<Self>,
    ) -> Result<Asked, String> {
        let (t, _) = self.muse_thread(id)?;
        let title = t.title.clone();
        let about = self.muse_concerning(Kind::Stop, t);
        if !self.muse_busy(id) {
            return Err("That thread isn't working, so there's nothing to stop.".into());
        }
        self.bots.muse.pace.stop(now_ms())?;
        if self.is_muse_thread(id) && self.muse_began(id) {
            self.interrupt(id, cx);
            self.muse_keep(request, what, about, Asked::Done, cx);
            return Ok(Asked::Done);
        }
        self.muse_room()?;
        self.bots.muse.pace.may_ask(now_ms())?;
        self.muse_keep(request, what, about, Asked::Waiting, cx);
        let turn = self.live.get(id).and_then(|l| l.turn_started);
        self.muse_ask(
            id,
            "Muse wants to stop this thread",
            format!("Thread: {title}"),
            request,
            Act::Stop { turn },
            cx,
        );
        Ok(Asked::Waiting)
    }

    /// Whether `id` has a turn to stop, or sub-agents out (as one that failed or paused may).
    fn muse_busy(&self, id: &str) -> bool {
        self.live.get(id).is_some_and(|l| l.turn_started.is_some())
            || self.thread_state(id) == ThreadState::Working
            || !self.running_children(id).is_empty()
    }

    /// Room for one more on the person's plate.
    fn muse_room(&self) -> Result<(), String> {
        match self.muse_control().map_or(0, Control::waiting) {
            n if n >= MAX_WAITING => Err(format!(
                "Nothing was asked: {n} requests from Muse wait for a yes or a no already, {}.",
                self.muse_place(true)
            )),
            _ => Ok(()),
        }
    }

    fn muse_keep(
        &mut self,
        request: &str,
        what: &str,
        about: About,
        state: Asked,
        cx: &mut Context<Self>,
    ) {
        self.muse_change(|c| c.keep(request, what.into(), about, state, now_ms()), cx);
    }

    fn muse_concerning(&self, kind: Kind, t: &Thread) -> About {
        About {
            kind,
            thread: t.id.clone(),
            title: t.title.clone(),
            project: self.project_dir(t).unwrap_or_default(),
        }
    }

    // ---------- the cards ----------

    /// Muse's cards that are up: thread and request.
    fn muse_cards(&self) -> Vec<(String, String)> {
        (self.live.iter())
            .flat_map(|(thread, l)| {
                (l.permissions.iter())
                    .filter(|p| is_card(&p.request_id))
                    .map(|p| (thread.clone(), p.request_id.clone()))
            })
            .collect()
    }

    /// Put a card on `thread`, and do `act` if the person allows it.
    fn muse_ask(
        &mut self,
        thread: &str,
        title: &str,
        detail: String,
        request: &str,
        act: Act,
        cx: &mut Context<Self>,
    ) {
        self.ensure_loaded(thread, cx);
        self.live.entry(thread.to_string()).or_default();
        // It outlives a turn that ends under it; a message of the person's takes it down.
        let (card, rx) = self.browser_ask_card(MUSE_PREFIX, thread, title.into(), detail, true, cx);
        let (thread, request) = (thread.to_string(), request.to_string());
        cx.spawn(async move |this, cx| {
            let began = Instant::now();
            let decision = loop {
                match rx.try_recv() {
                    Ok(d) => break Some(d),
                    Err(async_channel::TryRecvError::Closed) => break None,
                    Err(async_channel::TryRecvError::Empty) => {}
                }
                let up = this
                    .update(cx, |ws, _| ws.browser_ask_pending(&thread, &card))
                    .unwrap_or(false);
                if !up || began.elapsed() > ASK_WAIT {
                    let _ = this.update(cx, |ws, cx| ws.browser_withdraw(&thread, &card, cx));
                    break None;
                }
                cx.background_executor()
                    .timer(Duration::from_millis(200))
                    .await;
            };
            let _ = this.update(cx, |ws, cx| {
                ws.muse_decided(&thread, &request, act, decision, cx)
            });
        })
        .detach();
    }

    fn muse_decided(
        &mut self,
        thread: &str,
        request: &str,
        act: Act,
        decision: Option<Decision>,
        cx: &mut Context<Self>,
    ) {
        // Turned off with the card up: it's settled already, and a late yes does nothing.
        let hash = control::digest(request);
        if !(self.muse_control())
            .is_some_and(|c| (c.requests.iter()).any(|r| r.is(&hash) && r.state == Asked::Waiting))
        {
            return;
        }
        let allowed = matches!(decision, Some(Decision::Allow | Decision::AllowForSession));
        let (label, title) = (
            match &act {
                Act::Start { .. } => "Start a thread",
                Act::Send { .. } => "Send a message",
                Act::Stop { .. } => "Stop a thread",
            },
            (self.thread(thread).map(|t| t.title.clone())).unwrap_or_default(),
        );
        match &decision {
            Some(Decision::Deny) => self.bots.muse.pace.answered(false, now_ms()),
            Some(_) => self.bots.muse.pace.answered(true, now_ms()),
            None => {}
        }
        let begins = matches!(act, Act::Start { .. });
        // Allowed, it's still only done if Muse may do it now: the person may have turned it
        // off, or taken the project back, while the card was up.
        let done = match allowed {
            true => self.muse_act(thread, request, act, cx),
            false => Err(String::new()),
        };
        let state = match (&done, &decision) {
            (Ok(()), _) => Asked::Done,
            (Err(_), Some(Decision::Deny)) => Asked::Denied,
            (Err(_), Some(_)) => Asked::Changed,
            (Err(_), None) => Asked::Dropped,
        };
        let said = match (&done, &decision) {
            (Ok(()), _) => "you allowed it".to_string(),
            (Err(_), Some(Decision::Deny)) => "you said no".to_string(),
            (Err(why), Some(_)) => format!("not done. {why}"),
            (Err(_), None) => "not answered".to_string(),
        };
        if let Some(id) = self.muse_bot().map(|b| b.id.clone()) {
            let failed = allowed && done.is_err();
            self.bot_note(&id, format!("{label} “{title}”: {said}"), failed);
        }
        self.muse_settle(request, state, cx);
        if begins && state != Asked::Done {
            self.muse_drop_empty(thread, cx);
        }
        for w in self.bots.muse.waiting.remove(request).unwrap_or_default() {
            let _ = w.try_send(());
        }
    }

    /// Do what the person allowed.
    fn muse_act(
        &mut self,
        thread: &str,
        request: &str,
        act: Act,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if (self.muse_control()).is_none_or(|c| !c.on || c.mode != Mode::Start) {
            return Err("Muse may not start work any more.".into());
        }
        let t = self.muse_thread(thread)?.0.clone();
        if let Act::Start { on, .. } | Act::Send { on, .. } = &act
            && self.muse_runs_on(&t) != *on
        {
            return Err(CHANGED.into());
        }
        match act {
            Act::Start {
                project,
                prompt,
                on,
            } => {
                if !self.muse_control().is_some_and(|c| c.allows(&project)) {
                    return Err("Its project isn't shared with Muse any more.".into());
                }
                self.send_to(thread, control::from_muse(&prompt), vec![], cx);
                self.muse_hold(thread, request, on);
            }
            Act::Send { message, on } => {
                self.muse_can_message(&t)?;
                let message = control::from_muse(&message);
                self.send_as(thread, message, vec![], Some(FollowUp::Queue), cx);
                self.muse_hold(thread, request, on);
            }
            Act::Stop { turn } => {
                if self.live.get(thread).and_then(|l| l.turn_started) != turn {
                    return Err("What it was doing is over.".into());
                }
                self.interrupt(thread, cx)
            }
        }
        Ok(())
    }

    /// Take away a thread made for a card that came to nothing. One with something in it (the
    /// person wrote there instead) stays.
    fn muse_drop_empty(&mut self, thread: &str, cx: &mut Context<Self>) {
        let empty = match self.live.get(thread).filter(|l| l.loaded) {
            Some(l) => l.items.is_empty() && l.queued.is_empty() && l.turn_started.is_none(),
            None => self
                .store
                .items(thread)
                .is_ok_and(|i: Vec<Item>| i.is_empty()),
        };
        if !empty || !self.is_muse_thread(thread) {
            return;
        }
        self.delete_thread(thread, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::{CONTINUE, RESUME_MESSAGE, began};
    use trek_core::bots::muse_control::from_muse;
    use trek_core::store::Item;

    fn said(text: &str) -> Item {
        Item::User {
            text: text.into(),
            images: vec![],
            at: None,
            resume: None,
            aside: false,
        }
    }

    #[test]
    fn whose_the_last_turn_is() {
        let muse = || said(&from_muse("Fix it"));
        let end = || Item::TurnEnd {
            at: 1,
            took_secs: 1,
        };
        assert!(!began(&[]) && !began(&[said("hi")]) && began(&[muse()]));
        // Steered by the person, gone on with after a limit, a quit or a sub-agent: still Muse's.
        for more in [
            "and the docs",
            CONTINUE,
            RESUME_MESSAGE,
            "[Trek] Sub-agent x",
        ] {
            assert!(began(&[end(), muse(), said(more)]), "{more}");
        }
        for more in [CONTINUE, RESUME_MESSAGE, "[Trek] Sub-agent x"] {
            assert!(began(&[muse(), end(), said(more)]), "{more}");
            assert!(!began(&[said("hi"), end(), said(more)]), "{more}");
            assert!(!began(&[muse(), end(), said("hi"), end(), said(more)]));
        }
        // The person's next turn is theirs.
        assert!(!began(&[muse(), end(), said("and the docs")]));
        assert!(began(&[said("hi"), end(), muse()]));
    }
}
