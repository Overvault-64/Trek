//! Bots (sidebar › Bots): a message page. On the left, every bot in one list, each with its
//! character, its role, its newest line, when, what's unseen and what it's doing. On the right, a
//! plain chat with the one picked: you send it a task and it does it. A Trek bot's chat is its
//! threads, shown as the bot's replies with the steps it took ticked off and a card for how the
//! task ended; another platform's bot is its conversation there. Columns show several bots'
//! chats as columns, each with its own composer. Everything else (setup, schedule, controls,
//! activity) is in the bot's settings sheet, behind its header.
//!
//! New bot makes one of Trek's own (a role, a name, a character, standing instructions);
//! Connect adds one from another platform, its credential kept in the keychain only. A Telegram
//! bot is a way in to one of Trek's: its page pairs a person (a code, as a link and a QR), says
//! who answers, and shows each chat as it goes (`crate::workspace::bot_gateway`).
//!
//! Another platform's words are drawn as plain text: no markdown, links or cards, nothing run.
//! What Trek's own agents say (a Trek bot's answers, also those it gave in a chat app) is drawn
//! as any thread's answer is.

mod access;
mod activity;
mod cast;
mod chat_app;
mod desk;
mod digest;
mod events;
mod fold;
mod ground;
mod group;
mod memory;
mod muse;
mod muse_deploy;
mod muse_settings;
mod portrait;
pub(crate) mod staff;
pub(crate) use cast::Character;
use portrait::{Mood, portrait};

use crate::activity::title_label;
use crate::scale::{radius, text, to_rems};
use crate::ui;
use crate::workspace::bots::{MausBotSignIn, NewTrekBot};
use crate::workspace::{Route, SettingsPage, ThreadState, Workspace};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::text::TextViewState;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Selectable as _, Sizable as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use trek_core::bots::access::Access;
use trek_core::bots::events::On;
use trek_core::bots::{
    Account, Author, Avatar, Bot, Config, Control, PALS, Platform, ROLES, Role as Job, Schedule,
    Status, TrekBot, Uses,
};
use trek_core::store::{Item, ToolStatus};
use trek_core::{AgentId, Effort};
use trek_i18n::{Said, t};

/// The widest a chat's messages get, centred in a wide window.
const CHAT_W: f32 = 760.;
/// The most bots side by side.
const BOARD_MOST: usize = 4;
/// The most steps listed under a task; older ones fold into "and N earlier steps".
const STEPS_SHOWN: usize = 6;

/// Connect a bot from another platform, under way.
struct Adding {
    platform: Option<Platform>,
    checking: bool,
    account: Option<Account>,
    error: Option<String>,
    /// Which of the account's bots to import.
    picked: Vec<bool>,
    /// MausBot: the sign-in waiting for Allow there, with the code it shows.
    signing: Option<MausBotSignIn>,
    /// MausBot: where it answers and the session it gave Trek, once allowed (the credential the
    /// bots picked are added with).
    session: Option<(String, String)>,
}

/// Hire a bot, under way.
struct Hiring {
    role: Option<&'static Job>,
    avatar: Avatar,
    customized: bool,
    agent: Option<AgentId>,
    error: Option<String>,
    /// The schedule fields are open.
    schedule: bool,
    /// The folder it works in (a Study partner's study folder; none: its own).
    folder: Option<std::path::PathBuf>,
    /// What it's given from the start, for a role that needs something (`trek_core::bots::Uses`).
    access: Access,
}

/// New group (or a group's settings), under way.
struct Grouping {
    /// The group being changed (none: a new one).
    editing: Option<String>,
    /// Its bots, in the order picked.
    picked: Vec<String>,
    lead: Option<String>,
    error: Option<String>,
    /// Remove was pressed once.
    confirm_remove: bool,
}

/// One text field and whether it's many lines.
enum Field {
    Line(Entity<InputState>),
    Text(Entity<TextareaState>),
}

impl Field {
    fn value(&self, cx: &App) -> String {
        match self {
            Field::Line(s) => s.read(cx).value().to_string(),
            Field::Text(s) => s.read(cx).value().to_string(),
        }
    }

    fn set(&self, value: &str, window: &mut Window, cx: &mut App) {
        match self {
            Field::Line(s) => s.update(cx, |s, cx| s.set_value(value.to_string(), window, cx)),
            Field::Text(s) => s.update(cx, |s, cx| s.set_value(value.to_string(), window, cx)),
        }
    }

    fn view(&self, label: impl Into<SharedString>) -> AnyElement {
        match self {
            Field::Line(s) => Input::new(s).small().into_any_element(),
            Field::Text(s) => Textarea::new(s)
                .aria_label(label.into())
                .text_size(px(text::BODY))
                .into_any_element(),
        }
    }
}

/// The text fields the page edits.
struct Fields {
    name: Field,
    instructions: Field,
    model: Field,
    description: Field,
    short: Field,
    commands: Field,
    role: Field,
    schedule: Field,
    routine: Field,
    secret: Field,
    endpoint: Field,
    remote: Field,
    /// A Grok Bot routine's reply relay.
    relay: Field,
    /// Where the person's Worker for Muse is.
    worker: Field,
    message: Entity<TextareaState>,
    search: Entity<InputState>,
    group_name: Entity<InputState>,
    memory_add: Entity<InputState>,
    memory_edit: Entity<InputState>,
    /// A rule for one bot alone, as typed in its Access.
    bot_rule: Entity<InputState>,
    /// The vendor number the product digest's sales are asked for with.
    vendor: Entity<InputState>,
    /// A school calendar to give a bot: what to call it, and its address.
    feed_name: Entity<InputState>,
    feed_address: Entity<InputState>,
    /// What work the owner is looking for, on a bot's CV and drafts page.
    criteria: Field,
    /// Whose emails a bot starts on, and what they're about.
    people: Field,
    about: Field,
    /// What a bot does when something happens, one for each thing (`events::at`).
    events: [Field; 4],
}

pub struct BotsView {
    workspace: Entity<Workspace>,
    focus: FocusHandle,
    /// Several bots' chats side by side.
    board: bool,
    adding: Option<Adding>,
    hiring: Option<Hiring>,
    grouping: Option<Grouping>,
    staff: staff::StaffPage,
    /// The memory note being edited in the settings sheet.
    memory_editing: Option<String>,
    /// The group chat's scroll, and how many lines it had when last drawn (it follows new ones
    /// to the bottom, as a chat does).
    group_scroll: ScrollHandle,
    group_seen_lines: Option<(String, usize)>,
    /// A bot's chat's scroll, and what it showed when last drawn (whose chat, how many
    /// messages): it opens at the newest and follows new ones there.
    chat_scroll: ScrollHandle,
    chat_seen: std::cell::RefCell<Option<(String, Option<String>, usize)>>,
    /// The picked bot's settings sheet is open.
    settings: bool,
    /// The chat app bot whose pairing card is open in its settings.
    pairing: Option<String>,
    /// The Trek bot a chat app's bot is being connected for (it answers, once added).
    connect_for: Option<String>,
    /// The conversation shown, per bot (an external bot with several).
    conversation: Option<(String, String)>,
    /// Trek bots whose next message starts a new chat (a thread of its own).
    fresh: HashSet<String>,
    /// Files to go with the next message.
    files: Vec<PathBuf>,
    fields: Fields,
    /// Each side-by-side column's composer, by bot.
    columns: HashMap<String, Entity<InputState>>,
    /// The bot the settings fields were filled from.
    filled_for: Option<String>,
    /// The bot the composer's placeholder names.
    named_for: Option<String>,
    saving: bool,
    note: Option<(String, bool)>,
    /// What went wrong turning a routine's replies on.
    replies_error: Option<Said>,
    /// The workspace's pick count last seen (`BotsState::picks`).
    picks: u64,
    /// The bot whose Remove was pressed once (the second press removes it).
    confirm_remove: Option<String>,
    /// Runs of looks opened in its Activity, by when each began.
    looks_open: HashSet<i64>,
    /// The character in the empty page's lineup under the pointer (it bounces, excited).
    pal_hover: Option<u8>,
    /// Trek bots' answers as markdown, by their text (theirs come from Trek's own agents, as any
    /// thread's do; other platforms' bots stay plain text).
    answers: std::cell::RefCell<HashMap<String, Entity<TextViewState>>>,
    /// The list of bots or a page, where there's no room for both.
    fold: fold::Fold,
    /// Muse's own page, once its bot was opened.
    muse: Option<muse::Page>,
    /// Its Worker's deploy, while there's one to show.
    deploy: Option<muse_deploy::Deploy>,
    /// A school calendar being added in the settings sheet.
    feed: ground::AddFeed,
    /// The picked bot's CV and drafts page.
    desk: desk::DeskPage,
    _subs: Vec<Subscription>,
}

impl BotsView {
    pub fn new(workspace: Entity<Workspace>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let line = |placeholder: String, window: &mut Window, cx: &mut Context<Self>| {
            Field::Line(cx.new(|cx| InputState::new(window, cx).placeholder(placeholder)))
        };
        let text =
            |placeholder: String, rows: usize, window: &mut Window, cx: &mut Context<Self>| {
                Field::Text(cx.new(|cx| {
                    TextareaState::new(window, cx)
                        .auto_grow(rows, 12)
                        .placeholder(placeholder)
                }))
            };
        let fields = Fields {
            name: line(t!("managers-key-name"), window, cx),
            instructions: text(t!("bot-field-instructions"), 4, window, cx),
            model: line(t!("settings-general-model"), window, cx),
            description: text(t!("bot-field-description"), 2, window, cx),
            short: line(t!("bot-field-short"), window, cx),
            commands: text(t!("bot-field-commands"), 3, window, cx),
            role: line(t!("bot-field-role"), window, cx),
            schedule: line(t!("bot-field-schedule"), window, cx),
            routine: text(t!("bot-field-routine"), 3, window, cx),
            secret: Field::Line(cx.new(|cx| {
                InputState::new(window, cx)
                    .masked(true)
                    .placeholder(t!("managers-key-paste"))
            })),
            endpoint: line("https://…".into(), window, cx),
            remote: line(t!("market-ask-optional"), window, cx),
            relay: line(trek_core::bots::reply::RELAY_HINT.into(), window, cx),
            worker: line(
                trek_core::bots::muse_control::ADDRESS_HINT.into(),
                window,
                cx,
            ),
            message: cx.new(|cx| {
                TextareaState::new(window, cx)
                    .auto_grow(1, 8)
                    .placeholder(t!("composer-message"))
                    .submit_on_enter(true)
            }),
            search: cx.new(|cx| InputState::new(window, cx).placeholder(t!("sidebar-search"))),
            group_name: cx.new(|cx| InputState::new(window, cx).placeholder(t!("bot-field-group"))),
            memory_add: cx
                .new(|cx| InputState::new(window, cx).placeholder(t!("bot-field-memory"))),
            memory_edit: cx.new(|cx| InputState::new(window, cx)),
            bot_rule: cx.new(|cx| InputState::new(window, cx).placeholder(t!("bot-field-rule"))),
            vendor: cx.new(|cx| InputState::new(window, cx).placeholder(t!("bot-field-vendor"))),
            feed_name: cx
                .new(|cx| InputState::new(window, cx).placeholder(t!("bot-field-feed-name"))),
            // It usually has a token in it.
            feed_address: cx.new(|cx| {
                InputState::new(window, cx)
                    .masked(true)
                    .placeholder(t!("bot-field-feed"))
            }),
            criteria: text(t!("bot-field-criteria"), 3, window, cx),
            people: line(t!("bot-field-people"), window, cx),
            about: line(t!("bot-field-about"), window, cx),
            events: [(); 4].map(|()| text(t!("bot-event-ask"), 2, window, cx)),
        };
        let mut subs = vec![cx.observe(&workspace, |this: &mut Self, _, cx| {
            this.sync_muse(cx);
            this.sync_deploy(cx);
            cx.notify()
        })];
        subs.push(cx.subscribe_in(
            &fields.message,
            window,
            |this, _, e: &InputEvent, window, cx| {
                if matches!(e, InputEvent::PressEnter { .. }) {
                    this.send(window, cx);
                }
            },
        ));
        subs.push(cx.observe(&fields.search, |_, _, cx| cx.notify()));
        subs.push(cx.observe(&fields.vendor, |_, _, cx| cx.notify()));
        for f in &fields.events {
            if let Field::Text(f) = f {
                subs.push(cx.observe(f, |_, _, cx| cx.notify()));
            }
        }
        // What's typed after an @ changes the names suggested.
        subs.push(cx.observe(&fields.message, |_, _, cx| cx.notify()));
        BotsView {
            workspace,
            focus: cx.focus_handle(),
            board: false,
            adding: None,
            hiring: None,
            grouping: None,
            staff: Default::default(),
            memory_editing: None,
            group_scroll: ScrollHandle::new(),
            group_seen_lines: None,
            chat_scroll: ScrollHandle::new(),
            chat_seen: Default::default(),
            settings: false,
            pairing: None,
            connect_for: None,
            conversation: None,
            fresh: HashSet::new(),
            files: vec![],
            fields,
            columns: HashMap::new(),
            filled_for: None,
            named_for: None,
            saving: false,
            note: None,
            replies_error: None,
            picks: 0,
            confirm_remove: None,
            looks_open: HashSet::new(),
            pal_hover: None,
            answers: Default::default(),
            fold: Default::default(),
            muse: None,
            deploy: None,
            feed: Default::default(),
            desk: Default::default(),
            _subs: subs,
        }
    }

    pub fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }

    fn selected(&self, cx: &App) -> Option<Bot> {
        let ws = self.workspace.read(cx);
        ws.bots
            .selected
            .as_deref()
            .and_then(|id| ws.bot(id))
            .cloned()
    }

    fn pick(&mut self, id: String, cx: &mut Context<Self>) {
        self.leave_for_another_bot();
        self.workspace
            .update(cx, |ws, cx| ws.select_bot(Some(id), cx));
        cx.notify();
    }

    /// What belongs to the bot on screen goes when another is picked, from the list or from
    /// elsewhere (an alert, the palette): Hire, Connect and a new group close, and so do its
    /// settings sheet, a note being edited, a removal being confirmed and files attached.
    /// Settings left open would show over the next bot's chat and cover its composer.
    fn leave_for_another_bot(&mut self) {
        self.fold.list = false;
        self.adding = None;
        self.hiring = None;
        self.grouping = None;
        self.staff.leave();
        self.memory_editing = None;
        self.settings = false;
        self.desk = Default::default();
        self.confirm_remove = None;
        self.note = None;
        self.files.clear();
    }

    fn start_hiring(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.clear_fields(window, cx);
        self.fold.list = false;
        self.adding = None;
        self.grouping = None;
        self.settings = false;
        self.board = false;
        // Whether the Career template can offer a GitHub profile.
        self.workspace.update(cx, |ws, cx| ws.github_check(cx));
        self.hiring = Some(Hiring {
            role: None,
            avatar: Avatar::Pal(1),
            customized: false,
            agent: None,
            error: None,
            schedule: false,
            folder: None,
            access: Access::safe(),
        });
        cx.notify();
    }

    fn start_connecting(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.clear_fields(window, cx);
        self.fold.list = false;
        self.connect_for = None;
        self.hiring = None;
        self.grouping = None;
        self.settings = false;
        self.board = false;
        self.adding = Some(Adding {
            platform: None,
            checking: false,
            account: None,
            error: None,
            picked: vec![],
            signing: None,
            session: None,
        });
        cx.notify();
    }

    fn clear_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for f in [
            &self.fields.secret,
            &self.fields.endpoint,
            &self.fields.name,
            &self.fields.model,
            &self.fields.remote,
            &self.fields.role,
            &self.fields.instructions,
            &self.fields.schedule,
            &self.fields.routine,
            &self.fields.people,
            &self.fields.about,
        ] {
            f.set("", window, cx);
        }
        self.filled_for = None;
    }

    /// A role picked in Hire a bot: its name, character and instructions to start from.
    fn hire_role(&mut self, role: &'static Job, window: &mut Window, cx: &mut Context<Self>) {
        let f = &self.fields;
        f.name.set(role.name, window, cx);
        let title = match role.key {
            "own" => String::new(),
            _ => role.title().shown().into_owned(),
        };
        f.role.set(&title, window, cx);
        f.instructions.set(role.instructions, window, cx);
        // A Study partner starts from its guide and the study folder, with its daily review
        // nudge on the schedule. Any role's is shown, so it can be changed or cleared.
        let before = self.hiring.as_ref().and_then(|h| h.role);
        let is_partner = |r: &Job| r.key == trek_core::bots::partner::KEY;
        let anew = !role.schedule.is_empty()
            || before.is_some_and(|r| is_partner(r) || !r.schedule.is_empty());
        if anew {
            f.schedule.set(role.schedule, window, cx);
            f.routine.set(role.routine, window, cx);
        }
        let partner = is_partner(role).then(crate::study_partner::template);
        let error = match &partner {
            Some(Ok(t)) => {
                f.instructions.set(&t.instructions, window, cx);
                f.schedule.set(&t.schedule, window, cx);
                f.routine.set(&t.routine, window, cx);
                None
            }
            Some(Err(e)) => Some(t!(
                "bot-study-folder-failed",
                error = Said::of(e.as_ref()).shown().into_owned()
            )),
            None => None,
        };
        if let Some(h) = self.hiring.as_mut() {
            h.role = Some(role);
            if !h.customized {
                h.avatar = Avatar::available(&self.workspace.read(cx).bots.bots, role.pal);
            }
            h.error = error;
            h.folder = partner.and_then(Result::ok).map(|t| t.folder);
            // One the owner typed stays, and stays in sight.
            h.schedule = h.folder.is_some() || !role.schedule.is_empty() || (h.schedule && !anew);
            h.access = Access::safe();
            if role.uses == Uses::Career {
                for s in [trek_core::desk::CV, trek_core::desk::JOBS] {
                    h.access.set(s, true);
                }
            }
        }
        cx.notify();
    }

    /// The settings fields, filled from `bot` (once per bot, so typing isn't undone).
    fn fill(&mut self, bot: &Bot, window: &mut Window, cx: &mut Context<Self>) {
        if self.filled_for.as_deref() == Some(&bot.id) {
            return;
        }
        self.filled_for = Some(bot.id.clone());
        self.feed = Default::default();
        // The owner may have been to System Settings since.
        if bot.trek.is_some() {
            self.workspace.update(cx, |ws, cx| {
                ws.apple_check(true, cx);
                ws.github_check(cx);
            });
        }
        let f = &self.fields;
        f.name.set(&bot.name, window, cx);
        let c = &bot.config;
        f.model
            .set(c.model.as_deref().unwrap_or_default(), window, cx);
        f.description
            .set(c.description.as_deref().unwrap_or_default(), window, cx);
        f.short.set(
            c.short_description.as_deref().unwrap_or_default(),
            window,
            cx,
        );
        f.commands
            .set(c.commands.as_deref().unwrap_or_default(), window, cx);
        let t = bot.trek.clone().unwrap_or_default();
        f.instructions.set(
            if bot.platform == Platform::Trek {
                &t.instructions
            } else {
                c.instructions.as_deref().unwrap_or_default()
            },
            window,
            cx,
        );
        f.role.set(&t.role, window, cx);
        f.schedule.set(
            &t.schedule.map(|s| s.text()).unwrap_or_default(),
            window,
            cx,
        );
        f.routine.set(&t.routine, window, cx);
        f.relay
            .set(bot.replies.as_deref().unwrap_or_default(), window, cx);
        let worker = bot.control.as_ref().map(|c| c.worker.as_str());
        f.worker.set(worker.unwrap_or_default(), window, cx);
        self.events_fill(bot, window, cx);
        self.note = None;
        self.replies_error = None;
    }

    // ---------- actions ----------

    fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(g) = self.shown_group(cx) {
            self.send_group(&g.id, window, cx);
            return;
        }
        if self.shown_staff(cx) {
            return self.send_staff(window, cx);
        }
        let Some(bot) = self.selected(cx) else { return };
        let text = self.fields.message.read(cx).value().to_string();
        if text.trim().is_empty() && self.files.is_empty() {
            return;
        }
        if bot.paused && bot.platform != Platform::Trek {
            return;
        }
        let files = std::mem::take(&mut self.files);
        if bot.platform == Platform::Trek && self.fresh.remove(&bot.id) {
            self.workspace
                .update(cx, |ws, cx| ws.bot_new_chat(&bot.id, text, files, cx));
        } else {
            let conversation = match bot.platform {
                Platform::Trek => None,
                _ => self.conversation_of(&bot, cx),
            };
            self.workspace.update(cx, |ws, cx| {
                ws.bot_send(&bot.id, conversation, text, files, cx)
            });
        }
        self.clear_message(window, cx);
        cx.notify();
    }

    fn clear_message(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.fields
            .message
            .update(cx, |s, cx| s.set_value(String::new(), window, cx));
    }

    /// Send what's typed in `bot`'s side-by-side column.
    fn send_column(&mut self, bot: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.columns.get(bot).cloned() else {
            return;
        };
        let text = state.read(cx).value().to_string();
        if text.trim().is_empty() {
            return;
        }
        let Some(b) = self.workspace.read(cx).bot(bot).cloned() else {
            return;
        };
        if b.paused && b.platform != Platform::Trek {
            return;
        }
        let conversation = match b.platform {
            Platform::Trek => None,
            _ => self.conversation_of(&b, cx),
        };
        self.workspace.update(cx, |ws, cx| {
            ws.bot_send(bot, conversation, text, vec![], cx)
        });
        state.update(cx, |s, cx| s.set_value(String::new(), window, cx));
    }

    /// The conversation shown for `bot`: the one picked, else its standing one, else its newest.
    fn conversation_of(&self, bot: &Bot, cx: &App) -> Option<String> {
        if let Some((b, c)) = &self.conversation
            && *b == bot.id
        {
            return (!c.is_empty()).then(|| c.clone());
        }
        if bot.conversation.is_some() {
            return bot.conversation.clone();
        }
        let ws = self.workspace.read(cx);
        ws.bots
            .log(&bot.id)
            .and_then(|l| l.conversations().first().map(|c| c.0.clone()))
    }

    fn pick_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(t!("composer-attach").into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                this.files.extend(paths);
                cx.notify();
            });
        })
        .detach();
    }

    /// Pick a picture from disk for bot `id`, or for the bot being hired (`None`).
    fn pick_picture(&mut self, id: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(t!("bot-picture-use").into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                this.set_avatar(id.as_deref(), Avatar::Image(path), cx);
            });
        })
        .detach();
    }

    fn set_avatar(&mut self, id: Option<&str>, avatar: Avatar, cx: &mut Context<Self>) {
        match id {
            Some(id) => {
                let result = self
                    .workspace
                    .update(cx, |ws, cx| ws.bot_set_avatar(id, avatar, cx));
                if let Err(e) = result {
                    self.note = Some((e.shown().into_owned(), true));
                }
            }
            None => {
                if let Some(h) = self.hiring.as_mut() {
                    h.avatar = avatar;
                    h.customized = true;
                }
            }
        }
        cx.notify();
    }

    fn check(&mut self, cx: &mut Context<Self>) {
        let Some(platform) = self.adding.as_ref().and_then(|a| a.platform) else {
            return;
        };
        if platform == Platform::MausBot {
            self.mausbot_connect(cx);
            return;
        }
        let secret = self.fields.secret.value(cx);
        let endpoint = Some(self.fields.endpoint.value(cx)).filter(|e| !e.trim().is_empty());
        if secret.trim().is_empty() && platform != Platform::Custom {
            if let Some(a) = self.adding.as_mut() {
                a.error = Some(t!(
                    "bot-paste-first",
                    credential = platform
                        .credential()
                        .map_or_else(|| t!("bot-credential"), |c| c.shown().into_owned())
                ));
            }
            cx.notify();
            return;
        }
        let task = self
            .workspace
            .update(cx, |ws, cx| ws.bot_validate(platform, secret, endpoint, cx));
        if let Some(a) = self.adding.as_mut() {
            a.checking = true;
            a.error = None;
            a.account = None;
        }
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(a) = this.adding.as_mut() {
                    a.checking = false;
                    match result {
                        Ok(account) => {
                            a.picked = vec![true; account.bots.len()];
                            a.account = Some(account);
                        }
                        Err(e) => a.error = Some(e.said().shown().into_owned()),
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Connect MausBot: find it on this computer, ask it to let Trek in, and wait while the
    /// person checks the code and presses Allow there. Then list its bots, as Check does.
    fn mausbot_connect(&mut self, cx: &mut Context<Self>) {
        let task = self.workspace.update(cx, |ws, cx| ws.mausbot_sign_in(cx));
        if let Some(a) = self.adding.as_mut() {
            a.checking = true;
            a.error = None;
            a.account = None;
            a.signing = None;
            a.session = None;
        }
        cx.notify();
        cx.spawn(async move |this, cx| {
            let sign_in = match task.await {
                Ok(s) => s,
                Err(e) => {
                    let _ = this.update(cx, |this, cx| this.mausbot_failed(e.said(), cx));
                    return;
                }
            };
            let id = sign_in.id.clone();
            let _ = this.update(cx, |this, cx| {
                if let Some(a) = this.adding.as_mut() {
                    a.signing = Some(sign_in.clone());
                }
                cx.notify();
            });
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(1))
                    .await;
                // Left Connect, or started again: this sign-in is no longer asked about.
                let Ok(Some(task)) = this.update(cx, |this, cx| {
                    let waiting = this
                        .adding
                        .as_ref()
                        .and_then(|a| a.signing.as_ref())
                        .is_some_and(|s| s.id == id);
                    waiting.then(|| {
                        this.workspace
                            .update(cx, |ws, cx| ws.mausbot_signed_in(sign_in.clone(), cx))
                    })
                }) else {
                    return;
                };
                match task.await {
                    Ok(None) => continue,
                    Ok(Some(token)) => {
                        let base = sign_in.base.clone();
                        let _ = this.update(cx, |this, cx| this.mausbot_allowed(base, token, cx));
                        return;
                    }
                    Err(e) => {
                        let _ = this.update(cx, |this, cx| this.mausbot_failed(e.said(), cx));
                        return;
                    }
                }
            }
        })
        .detach();
    }

    fn mausbot_failed(&mut self, error: Said, cx: &mut Context<Self>) {
        if let Some(a) = self.adding.as_mut() {
            a.checking = false;
            a.signing = None;
            a.error = Some(error.shown().into_owned());
        }
        cx.notify();
    }

    /// MausBot let Trek in: list its bots with the session it gave.
    fn mausbot_allowed(&mut self, base: String, token: String, cx: &mut Context<Self>) {
        let task = self.workspace.update(cx, |ws, cx| {
            ws.bot_validate(Platform::MausBot, token.clone(), Some(base.clone()), cx)
        });
        if let Some(a) = self.adding.as_mut() {
            a.signing = None;
            a.session = Some((base, token));
        }
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(a) = this.adding.as_mut() {
                    a.checking = false;
                    match result {
                        Ok(account) => {
                            a.picked = vec![true; account.bots.len()];
                            a.account = Some(account);
                        }
                        Err(e) => {
                            a.session = None;
                            a.error = Some(e.said().shown().into_owned());
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Import what Connect checked: the account's bots picked, or one named by hand.
    fn import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(adding) = self.adding.as_ref() else {
            return;
        };
        let Some(platform) = adding.platform else {
            return;
        };
        let (secret, endpoint) = match &adding.session {
            Some((base, token)) => (token.clone(), Some(base.clone())),
            None => (
                self.fields.secret.value(cx),
                Some(self.fields.endpoint.value(cx)).filter(|e| !e.trim().is_empty()),
            ),
        };
        let name = self.fields.name.value(cx);
        let model = Some(self.fields.model.value(cx)).filter(|m| !m.trim().is_empty());
        let remotes: Vec<_> = adding
            .account
            .as_ref()
            .map(|a| {
                a.bots
                    .iter()
                    .zip(&adding.picked)
                    .filter(|(_, on)| **on)
                    .map(|(r, _)| r.clone())
                    .collect()
            })
            .unwrap_or_default();
        let remote_id = Some(self.fields.remote.value(cx)).filter(|r| !r.trim().is_empty());
        let result: anyhow::Result<Option<String>> = self.workspace.update(cx, |ws, cx| {
            let mut last = None;
            if remotes.is_empty() {
                let remote = remote_id.map(|id| trek_core::bots::Remote {
                    id: id.trim().to_string(),
                    name: name.clone(),
                    detail: String::new(),
                    conversation: None,
                });
                last = Some(ws.bot_add(
                    platform,
                    &secret,
                    endpoint.clone(),
                    remote,
                    &name,
                    model.clone(),
                    cx,
                )?);
            } else {
                for r in remotes {
                    // Each bot keeps its own copy of the credential, and its platform's name.
                    last = Some(ws.bot_add(
                        platform,
                        &secret,
                        endpoint.clone(),
                        Some(r),
                        "",
                        model.clone(),
                        cx,
                    )?);
                }
            }
            Ok(last)
        });
        match result {
            Ok(Some(id)) => {
                self.fields.secret.set("", window, cx);
                self.adding = None;
                // Connected from a Trek bot's settings: that bot answers.
                if let Some(answers) = self.connect_for.take() {
                    self.workspace
                        .update(cx, |ws, cx| ws.bot_set_answers(&id, Some(answers), cx));
                }
                self.pick(id, cx);
            }
            Ok(None) => {}
            Err(e) => {
                if let Some(a) = self.adding.as_mut() {
                    a.error = Some(Said::of(e.as_ref()).shown().into_owned());
                }
                cx.notify();
            }
        }
    }

    /// Hire the bot Hire a bot describes.
    fn hire(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(hiring) = self.hiring.as_ref() else {
            return;
        };
        let schedule = match parse_schedule(&self.fields.schedule.value(cx)) {
            Ok(s) => s,
            Err(e) => {
                if let Some(h) = self.hiring.as_mut() {
                    h.error = Some(e.shown().into_owned());
                }
                cx.notify();
                return;
            }
        };
        let mail = hiring.role.is_some_and(|r| r.uses == Uses::Mail);
        let (people, about) = (self.fields.people.value(cx), self.fields.about.value(cx));
        // Named, but nowhere to look: it would never start.
        let empty = |typed: &str| trek_core::bots::events::names(typed).is_empty();
        let named = !(empty(&people) && empty(&about));
        let ws = self.workspace.read(cx);
        let picked = (ws.bot_connections_offered().iter())
            .filter(|o| (o.kind).is_some_and(|(id, _)| id == trek_core::desk::mail::KIND))
            .any(|o| hiring.access.has(ws.conn(&o.name)));
        if mail && named && ws.mailboxes_in(&hiring.access).is_empty() {
            let why = match picked {
                // Not signed in yet, or its search is switched off.
                true => {
                    t!("bot-inbox-unread")
                }
                false => t!("bot-inbox-pick"),
            };
            if let Some(h) = self.hiring.as_mut() {
                h.error = Some(why);
            }
            cx.notify();
            return;
        }
        let new = NewTrekBot {
            name: self.fields.name.value(cx),
            role: self.fields.role.value(cx),
            instructions: self.fields.instructions.value(cx),
            agent: hiring.agent.clone(),
            model: None,
            effort: None,
            schedule,
            routine: self.fields.routine.value(cx),
            avatar: match hiring.avatar {
                Avatar::Image(_) => None,
                Avatar::Pal(n) if hiring.customized => Some(Avatar::Pal(n)),
                Avatar::Pal(n) => Some(Avatar::available(&self.workspace.read(cx).bots.bots, n)),
            },
            project: hiring.folder.clone(),
            access: Some(hiring.access.clone()),
            career: hiring.role.is_some_and(|r| r.uses == Uses::Career),
        };
        let avatar = hiring.avatar.clone();
        let made = self.workspace.update(cx, |ws, cx| ws.bot_add_trek(new, cx));
        match made {
            Ok(id) => {
                // A picture from disk is copied in under the bot's id, so it's set once it has one.
                if matches!(avatar, Avatar::Image(_)) {
                    self.set_avatar(Some(&id), avatar, cx);
                }
                // It looks from now on, where it was given an inbox and told what for.
                if mail {
                    self.workspace.update(cx, |ws, cx| {
                        ws.bot_event_names(&id, &people, &about, cx);
                        if !ws.bot_events(&id).watch(On::Email).unnamed() {
                            ws.bot_event_switch(&id, On::Email, true, cx);
                        }
                    });
                }
                self.hiring = None;
                self.clear_fields(window, cx);
                self.pick(id, cx);
            }
            Err(e) => {
                if let Some(h) = self.hiring.as_mut() {
                    h.error = Some(Said::of(e.as_ref()).shown().into_owned());
                }
                cx.notify();
            }
        }
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let Some(bot) = self.selected(cx) else { return };
        let caps = bot.platform.capabilities();
        let v = |f: &Field, cx: &App| Some(f.value(cx));
        let name = v(&self.fields.name, cx).filter(|n| !n.trim().is_empty());
        let mut config = Config::default();
        if caps.edit_name.yes() && bot.platform != Platform::Trek {
            config.name = name.clone();
        }
        if caps.edit_instructions.yes() && bot.platform != Platform::Trek {
            config.instructions = v(&self.fields.instructions, cx);
        }
        if caps.edit_model.yes() && bot.platform != Platform::Trek {
            config.model = v(&self.fields.model, cx).filter(|m| !m.trim().is_empty());
        }
        if caps.edit_profile.yes() {
            config.description = v(&self.fields.description, cx);
            config.short_description = v(&self.fields.short, cx);
            config.commands = v(&self.fields.commands, cx);
        }
        let trek = match bot.trek.clone() {
            Some(t) => match parse_schedule(&self.fields.schedule.value(cx)) {
                Ok(schedule) => Some(TrekBot {
                    role: self.fields.role.value(cx).trim().to_string(),
                    instructions: self.fields.instructions.value(cx).trim().to_string(),
                    schedule,
                    routine: self.fields.routine.value(cx).trim().to_string(),
                    ..t
                }),
                Err(e) => {
                    self.note = Some((e.shown().into_owned(), true));
                    cx.notify();
                    return;
                }
            },
            None => None,
        };
        self.saving = true;
        self.note = None;
        let task = self.workspace.update(cx, |ws, cx| {
            ws.bot_configure(&bot.id, name, config, trek, cx)
        });
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.saving = false;
                this.note = Some(match result {
                    Ok(()) => (t!("bot-saved"), false),
                    Err(e) => (e.shown().into_owned(), true),
                });
                // Read back what the platform has now.
                this.filled_for = None;
                cx.notify();
            });
        })
        .detach();
    }

    fn control(&mut self, control: Control, cx: &mut Context<Self>) {
        let Some(bot) = self.selected(cx) else { return };
        self.workspace
            .update(cx, |ws, cx| ws.bot_control(&bot.id, control, cx));
    }

    fn set_prefs(
        &mut self,
        agent: Option<AgentId>,
        model: Option<String>,
        effort: Option<Effort>,
        cx: &mut Context<Self>,
    ) {
        let Some(bot) = self.selected(cx) else { return };
        let result = self.workspace.update(cx, |ws, cx| {
            ws.bot_set_prefs(&bot.id, agent, model, effort, cx)
        });
        if let Err(e) = result {
            self.note = Some((e.shown().into_owned(), true));
            cx.notify();
        }
    }

    fn open_thread(&self, thread: String, cx: &mut Context<Self>) {
        self.workspace
            .update(cx, |ws, cx| ws.navigate(Route::Thread(thread), cx));
    }

    /// The bots side by side: up to `BOARD_MOST`, the picked one first, then the most recent.
    fn board_bots(&self, cx: &App) -> Vec<Bot> {
        let ws = self.workspace.read(cx);
        let mut bots: Vec<(i64, Bot)> = ws
            .bots
            .bots
            .iter()
            // Muse's chat is its own page, which is no column.
            .filter(|b| b.platform != Platform::Muse)
            .map(|b| (ws.bot_last(b).map_or(b.created, |(at, _)| at), b.clone()))
            .collect();
        bots.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
        let mut out: Vec<Bot> = vec![];
        if let Some(b) = self.selected(cx).filter(|b| b.platform != Platform::Muse) {
            out.push(b);
        }
        for (_, b) in bots {
            if out.len() >= BOARD_MOST {
                break;
            }
            if !out.iter().any(|o| o.id == b.id) {
                out.push(b);
            }
        }
        out
    }

    // ---------- drawing: the list ----------

    /// `alone`: in a page's place, as wide as it would be.
    fn list(&self, alone: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let ws = self.workspace.read(cx);
        let needing = ws.threads_calling();
        let selected = ws.bots.selected.clone();
        let query = self.fields.search.read(cx).value().trim().to_lowercase();
        let mut bots: Vec<&Bot> = ws
            .bots
            .bots
            .iter()
            .filter(|b| {
                query.is_empty()
                    || b.name.to_lowercase().contains(&query)
                    || b.role().to_lowercase().contains(&query)
            })
            .collect();
        // Newest first, as a messages app has them.
        bots.sort_by_key(|b| std::cmp::Reverse(ws.bot_last(b).map_or(b.created, |(at, _)| at)));
        let elsewhere = ws.bots.group.is_some() || self.grouping.is_some() || self.shown_staff(cx);
        let mut rows: Vec<(i64, AnyElement)> = bots
            .into_iter()
            .map(|bot| {
                let status = ws.bot_status(bot, &needing);
                let unread = ws.bot_unread(bot, &needing);
                let last = ws.bot_last(bot);
                let at = last.as_ref().map_or(bot.created, |(at, _)| *at);
                let active = selected.as_deref() == Some(&bot.id)
                    && self.adding.is_none()
                    && self.hiring.is_none()
                    && !elsewhere;
                let id = bot.id.clone();
                let trouble = ws.muse_trouble(bot).map(|why| why.shown().into_owned());
                let said = trouble.or(last.as_ref().map(|l| l.1.clone()));
                let line = row_line(bot, status, said.as_deref(), cx);
                let row = v_flex()
                    .id(SharedString::from(format!("bot-row-{}", bot.id)))
                    .test_support()
                    .role(Role::Button)
                    .aria_label(match unread {
                        0 => t!("bot-row", bot = &bot.name, status = status_name(status)),
                        n => t!(
                            "bot-row-new",
                            bot = &bot.name,
                            status = status_name(status),
                            count = n
                        ),
                    })
                    .child(
                        h_flex()
                            .px(px(10.))
                            .py(px(9.))
                            .gap(px(11.))
                            .rounded(px(radius::CARD))
                            .cursor_pointer()
                            .when(active, |el| {
                                el.bg(portrait::tint(bot, theme.foreground).opacity(0.15))
                            })
                            .when(!active, |el| {
                                el.hover(|s| s.bg(theme.foreground.opacity(0.035)))
                            })
                            .child(portrait(
                                &bot.avatar(),
                                48.,
                                portrait::mood(bot, status, ws),
                                unread,
                            ))
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap(px(2.))
                                    .child(
                                        h_flex()
                                            .gap(px(6.))
                                            .child(
                                                div()
                                                    .flex_none()
                                                    .max_w(px(130.))
                                                    .truncate()
                                                    .text_size(px(text::BODY))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .child(bot.name.clone()),
                                            )
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .truncate()
                                                    .text_size(to_rems(text::META))
                                                    .text_color(theme.muted_foreground)
                                                    .child(bot.role()),
                                            )
                                            .when_some(last.as_ref(), |el, (at, _)| {
                                                el.child(
                                                    div()
                                                        .flex_none()
                                                        .text_size(to_rems(text::META))
                                                        .text_color(theme.muted_foreground)
                                                        .child(clock(*at)),
                                                )
                                            }),
                                    )
                                    .child(
                                        h_flex()
                                            .gap(px(8.))
                                            .child(div().flex_1().min_w_0().child(line))
                                            .when(unread > 0, |el| {
                                                el.child(count_badge(
                                                    unread,
                                                    status == Status::NeedsYou,
                                                    cx,
                                                ))
                                            }),
                                    ),
                            ),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.board = false;
                        this.pick(id.clone(), cx)
                    }))
                    .into_any_element();
                (at, row)
            })
            .collect();
        // Groups sit among the bots, by when they last said anything.
        rows.extend(self.group_rows(ws, &query, cx));
        rows.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
        let rows: Vec<AnyElement> = rows.into_iter().map(|(_, r)| r).collect();
        let staff = self.staff_row(&query, cx);
        let empty = ws.bots.bots.is_empty();
        let has_search = !query.is_empty();
        v_flex()
            .id("bot-list")
            .test_support()
            .h_full()
            .map(|el| match alone {
                true => el.flex_1().min_w_0(),
                false => (el.w(px(fold::LIST_W)).flex_none())
                    .border_r_1()
                    .border_color(theme.foreground.opacity(0.06)),
            })
            .child(
                h_flex()
                    .flex_none()
                    .px(px(10.))
                    .pt(px(10.))
                    .pb(px(6.))
                    .gap(px(4.))
                    .child(
                        div().flex_1().min_w_0().child(
                            Input::new(&self.fields.search)
                                .small()
                                .prefix(
                                    Icon::new(gpui_kit::component::IconName::Search)
                                        .size(px(13.))
                                        .text_color(theme.muted_foreground),
                                )
                                .cleanable(true),
                        ),
                    )
                    .child(
                        ui::icon_button(
                            "bot-board",
                            crate::assets::Lucide::Columns2,
                            t!("bot-board"),
                        )
                        .selected(self.board)
                        .disabled(self.board_bots(cx).is_empty())
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.board = !this.board;
                            this.adding = None;
                            this.hiring = None;
                            this.settings = false;
                            cx.notify();
                        })),
                    )
                    .child(
                        ui::icon_button(
                            "group-add",
                            crate::assets::Lucide::Users,
                            t!("bot-group-new"),
                        )
                        .selected(self.grouping.as_ref().is_some_and(|g| g.editing.is_none()))
                        .on_click(
                            cx.listener(|this, _, window, cx| {
                                this.start_grouping(None, window, cx)
                            }),
                        ),
                    )
                    .child(
                        ui::icon_button("bot-add", crate::assets::Lucide::Plus, t!("bot-new"))
                            .on_click(
                                cx.listener(|this, _, window, cx| this.start_hiring(window, cx)),
                            ),
                    ),
            )
            .children(staff)
            .child(
                v_flex()
                    .id("bot-rows")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(px(6.))
                    .pb(px(6.))
                    .gap(px(1.))
                    .children(crate::seal_review::notice(
                        "bots-seal-notice",
                        &self.workspace,
                        cx,
                    ))
                    .when(empty && !ws.seal_waiting(), |el| {
                        el.child(
                            div()
                                .p(px(12.))
                                .text_size(px(text::LABEL))
                                .text_color(theme.muted_foreground)
                                .child(t!("bot-list-empty")),
                        )
                    })
                    .when(has_search && rows.is_empty() && !empty, |el| {
                        el.child(
                            div()
                                .p(px(12.))
                                .text_size(px(text::LABEL))
                                .text_color(theme.muted_foreground)
                                .child(t!("bot-list-no-match")),
                        )
                    })
                    .children(rows),
            )
            .into_any_element()
    }

    // ---------- drawing: one bot's chat ----------

    fn header(&self, bot: &Bot, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let ws = self.workspace.read(cx);
        let status = ws.bot_status(bot, &ws.threads_calling());
        let mood = portrait::mood(bot, status, ws);
        let trek = bot.platform == Platform::Trek;
        let fresh = self.fresh.contains(&bot.id);
        let id = bot.id.clone();
        let answers = bot
            .link
            .as_ref()
            .and_then(|l| l.answers.as_deref())
            .and_then(|a| ws.bot(a))
            .map(|b| b.name.clone());
        let sub = match (bot.platform, answers) {
            (Platform::Trek | Platform::Muse, _) => bot.role(),
            (p, Some(a)) => t!("bot-platform-answered-by", platform = p.label(), bot = a),
            (p, None) if bot.role().is_empty() => p.label().to_string(),
            (p, None) => format!("{} · {}", bot.role(), p.label()),
        };
        // Narrow, what it's doing goes under its name, in its role's place.
        let narrow = self.narrow();
        let chip = status.said().then(|| state_chip(bot, status, mood, cx));
        let (under, beside) = match narrow {
            true => (chip, None),
            false => (None, chip),
        };
        h_flex()
            .flex_none()
            .h(px(74.))
            .bg(portrait::tint(bot, theme.foreground).opacity(0.075))
            .px(px(if narrow { 14. } else { 20. }))
            .gap(px(if narrow { 6. } else { 10. }))
            .border_b_1()
            .border_color(theme.foreground.opacity(0.06))
            .children(self.list_button(cx))
            .child(
                h_flex()
                    .id("bot-header")
                    .test_support()
                    .role(Role::Button)
                    .aria_label(t!("bot-row-settings", bot = &bot.name))
                    .flex_1()
                    .min_w_0()
                    .gap(px(11.))
                    .cursor_pointer()
                    .child(portrait(
                        &bot.avatar(),
                        if narrow { 44. } else { 54. },
                        mood,
                        0,
                    ))
                    .child(
                        v_flex()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(text::TITLE))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(bot.name.clone()),
                            )
                            .when(!sub.is_empty() && under.is_none(), |el| {
                                el.child(
                                    div()
                                        .truncate()
                                        .text_size(to_rems(text::META))
                                        .text_color(theme.muted_foreground)
                                        .child(sub),
                                )
                            })
                            .children(under.map(|chip| h_flex().child(chip))),
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.settings = true;
                        cx.notify();
                    })),
            )
            .children(beside)
            .when(trek && Self::has_desk(bot), |el| {
                let bid = id.clone();
                el.child(
                    ui::icon_button("bot-desk-open", crate::icons::Mark::Cv, t!("bot-tool-cv"))
                        .selected(self.desk.open)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            match this.desk.open {
                                true => this.desk = Default::default(),
                                false => this.desk_open(&bid, cx),
                            }
                            cx.notify();
                        })),
                )
            })
            .when(trek, |el| {
                let bid = id.clone();
                el.child(
                    ui::icon_button(
                        "bot-browser",
                        crate::assets::Lucide::Globe,
                        t!("bot-browser-tip", bot = &bot.name),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.workspace
                            .update(cx, |ws, cx| ws.open_bot_browser(&bid, cx));
                    })),
                )
            })
            .when(trek, |el| {
                el.child(
                    ui::icon_button(
                        "bot-new-chat",
                        crate::icons::Mark::NewThread,
                        t!("palette-new-thread"),
                    )
                    .selected(fresh)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.fresh.remove(&id) {
                            this.fresh.insert(id.clone());
                        }
                        cx.notify();
                    })),
                )
            })
            .when(bot.platform == Platform::Muse, |el| {
                el.child(self.muse_reload(cx))
            })
            .child(
                ui::icon_button(
                    "bot-settings-open",
                    gpui_kit::component::IconName::Ellipsis,
                    t!("settings-title"),
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings = !this.settings;
                    cx.notify();
                })),
            )
            .into_any_element()
    }

    /// The chat with `bot`, as rows. `compact`: a side-by-side column.
    fn messages(&self, bot: &Bot, compact: bool, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out: Vec<AnyElement> = vec![];
        let mut day: Option<chrono::NaiveDate> = None;
        let mut divider = |at: Option<i64>, out: &mut Vec<AnyElement>, cx: &App| {
            let Some(d) = at.and_then(local_day) else {
                return;
            };
            if day != Some(d) {
                day = Some(d);
                out.push(day_divider(d, cx));
            }
        };
        if let Some(t) = bot.trek.clone() {
            let threads: Vec<String> = {
                let ws = self.workspace.read(cx);
                t.threads
                    .iter()
                    .filter(|id| ws.thread(id).is_some())
                    .cloned()
                    .collect()
            };
            for thread in threads {
                let (items, state, asks, model, title, from) = {
                    let ws = self.workspace.read(cx);
                    (
                        ws.bot_transcript(&thread),
                        ws.thread_state(&thread),
                        ws.bot_thread_asks(&thread).map(|a| a.shown().into_owned()),
                        thread_model(ws, &thread),
                        ws.thread(&thread)
                            .map(|t| task_title(&bot.name, &t.title))
                            .unwrap_or_default(),
                        ws.bot_thread_chat(&thread),
                    )
                };
                let tasks = turns(&items);
                let n = tasks.len();
                for (i, task) in tasks.into_iter().enumerate() {
                    let last = i + 1 == n;
                    divider(task.at, &mut out, cx);
                    // A chat app's thread says where its asks came from.
                    if i == 0
                        && let Some(from) = &from
                    {
                        out.push(aside_right(t!("bot-asked-from", chat = from), cx));
                    }
                    if !task.ask.is_empty() {
                        out.push(mine(&task.ask, compact, cx));
                    }
                    if !task.steps.is_empty() {
                        out.push(steps(&task.steps, compact, cx));
                    }
                    let working = last && state == ThreadState::Working;
                    if !task.answer.is_empty() {
                        let md = self.answer(&format!("{thread}#{i}"), &task.answer, cx);
                        out.push(reply(
                            bot,
                            model.as_deref(),
                            &task.answer,
                            Some(md),
                            compact,
                            cx,
                        ));
                    } else if working && !task.steps.iter().any(|(_, s)| *s == ToolStatus::Running)
                    {
                        // A step at work already turns in the list above.
                        out.push(working_line(bot, &task.steps, cx));
                    }
                    if last
                        && let Some(card) = result_card(
                            bot,
                            &thread,
                            &title,
                            state,
                            asks.clone(),
                            &task,
                            compact,
                            cx,
                        )
                    {
                        out.push(card);
                    }
                }
            }
            return out;
        }
        let (log, busy) = {
            let ws = self.workspace.read(cx);
            (
                ws.bots.log(&bot.id).cloned().unwrap_or_default(),
                ws.bots.busy.contains(&bot.id),
            )
        };
        let current = self.conversation_of(bot, cx);
        let messages = current
            .as_deref()
            .map(|c| log.conversation(c))
            .unwrap_or_default();
        // What a chat app's bot says is what Trek sent as it: a Trek agent's answer, or the
        // user's own words.
        let ours = bot.link.is_some();
        for m in &messages {
            divider(Some(m.at), &mut out, cx);
            out.push(match &m.author {
                Author::You => mine(&m.text, compact, cx),
                Author::Bot if ours => {
                    // A line break in the chat is a line break here (markdown would join them).
                    let lines = m.text.replace('\n', "  \n");
                    let md = self.answer(&format!("{}#{}", bot.id, m.id), &lines, cx);
                    reply(bot, None, &m.text, Some(md), compact, cx)
                }
                Author::Bot => reply(bot, None, &m.text, None, compact, cx),
                Author::Person(name) => person(name, &m.text, compact, cx),
            });
            // A Grok Bot routine's run: started from here, answered there or, with replies on,
            // here.
            if bot.platform == Platform::GrokBot && m.author == Author::You {
                let newest = messages
                    .iter()
                    .rev()
                    .find(|o| o.author == Author::You)
                    .is_some_and(|o| o.id == m.id);
                out.push(aside_right(self.run_words(bot, m, newest, cx), cx));
            }
            if !m.attachments.is_empty() {
                out.push(
                    div()
                        .w_full()
                        .text_size(to_rems(text::META))
                        .text_color(cx.theme().muted_foreground)
                        .when(m.author == Author::You, |el| el.text_right())
                        .child(t!("bot-attached", files = m.attachments.join(", ")))
                        .into_any_element(),
                );
            }
        }
        if busy {
            out.push(working_line(bot, &[], cx));
        }
        out
    }

    /// What's said under a Grok Bot run: where its answer is, or that it's awaited.
    fn run_words(
        &self,
        bot: &Bot,
        run: &trek_core::bots::Message,
        newest: bool,
        cx: &App,
    ) -> String {
        let ws = self.workspace.read(cx);
        let at = clock(run.at);
        let is_event = trek_core::bots::reply::is_event_id(&run.id);
        if ws.bot_answered(bot, &run.id) {
            return t!("bot-run-started", when = at);
        }
        if bot.replies.is_none() || !is_event || !bot.reply_events.contains(&run.id) {
            return match (newest, bot.replies.is_none()) {
                (true, true) => t!("bot-run-replies-off", when = at),
                _ => t!("bot-run-elsewhere", when = at),
            };
        }
        if ws.bot_run_awaiting_reply(bot, &run.id, run.at) {
            t!("bot-run-awaited", when = at)
        } else {
            t!("bot-run-unanswered", when = at)
        }
    }

    /// A Trek bot's answer as markdown, made once per message: `key` names where it's drawn (a
    /// thread's task, a group's line), as one view can't be drawn twice in a frame (two bots
    /// answering in the same words would abort the app).
    fn answer(&self, key: &str, text_: &str, cx: &mut Context<Self>) -> Entity<TextViewState> {
        let key = format!("{key}\u{0}{text_}");
        let mut answers = self.answers.borrow_mut();
        if let Some(md) = answers.get(&key) {
            return md.clone();
        }
        if answers.len() > 400 {
            answers.clear();
        }
        let md = cx.new(|cx| TextViewState::markdown(text_, cx));
        answers.insert(key, md.clone());
        md
    }

    fn chat(&self, bot: &Bot, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let (conflict, error, log, offline) = {
            let ws = self.workspace.read(cx);
            (
                ws.bot_conflict_words(&bot.id),
                ws.bots.errors.get(&bot.id).cloned(),
                ws.bots.log(&bot.id).cloned().unwrap_or_default(),
                ws.bot_offline(bot).then(|| ws.bot_unreached(bot)),
            )
        };
        let conversations = log.conversations();
        let waiting = log.waiting();
        let current = self.conversation_of(bot, cx);
        let messages = self.messages(bot, false, cx);
        let empty = messages.is_empty();
        // Opened, another chat picked or a message came in: to the newest, as a chat does. An
        // answer that grows as it's written keeps the newest in view when it was there.
        let showing = (bot.id.clone(), current.clone(), messages.len());
        let at_newest =
            (self.chat_scroll.offset().y + self.chat_scroll.max_offset().y).abs() < px(4.);
        if at_newest || self.chat_seen.borrow().as_ref() != Some(&showing) {
            self.chat_scroll.scroll_to_bottom();
        }
        *self.chat_seen.borrow_mut() = Some(showing);
        let id = bot.id.clone();
        // Several people write to a Telegram bot: each is a chat of its own, picked above.
        let chats = (bot.platform != Platform::Trek && conversations.len() > 1).then(|| {
            h_flex()
                .id("bot-conversations")
                .test_support()
                .flex_none()
                .px(px(20.))
                .pt(px(10.))
                .gap(px(6.))
                .flex_wrap()
                .children(conversations.iter().enumerate().map(|(i, (c, title, _))| {
                    let on = current.as_deref() == Some(c.as_str());
                    let waits = waiting.contains(c);
                    let (bid, cid) = (bot.id.clone(), c.clone());
                    let title = if title.is_empty() {
                        log.conversation(c)
                            .first()
                            .map(|m| one_line(&m.text, 24))
                            .unwrap_or_else(|| t!("bot-chat"))
                    } else {
                        title.clone()
                    };
                    h_flex()
                        .id(("bot-conversation", i))
                        .test_support()
                        .gap(px(6.))
                        .px(px(10.))
                        .py(px(4.))
                        .rounded_full()
                        .cursor_pointer()
                        .text_size(px(text::LABEL))
                        .when(on, |el| el.bg(theme.foreground.opacity(0.09)))
                        .when(!on, |el| {
                            el.border_1()
                                .border_color(theme.foreground.opacity(0.1))
                                .hover(|s| s.bg(theme.foreground.opacity(0.04)))
                        })
                        .child(title)
                        .when(waits, |el| el.child(dot(crate::palette::needs_you(cx))))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.conversation = Some((bid.clone(), cid.clone()));
                            this.workspace
                                .update(cx, |ws, cx| ws.bot_seen(&bid, &cid, cx));
                            cx.notify();
                        }))
                }))
                .into_any_element()
        });
        let strip = self.chat_strip(bot, current.as_deref(), &conversations, cx);
        let offline_banner = offline.filter(|_| conflict.is_none()).map(|why| {
            let id = bot.id.clone();
            banner(
                "bot-offline",
                why.shown().into_owned(),
                Some((
                    t!("composer-offline-try-now"),
                    Box::new(cx.listener(move |this, _, _, cx| {
                        this.workspace.update(cx, |ws, cx| ws.bot_retry(&id, cx))
                    })) as Click,
                )),
                false,
                cx,
            )
        });
        let conflict_banner = conflict.map(|words| {
            banner(
                "bot-conflict",
                words.shown().into_owned(),
                Some((
                    t!("bot-take-over"),
                    Box::new(cx.listener(|this, _, _, cx| this.control(Control::TakeOver, cx)))
                        as Click,
                )),
                false,
                cx,
            )
        });
        let error_banner = error.map(|e| {
            banner(
                "bot-error",
                e.shown().into_owned(),
                Some((
                    t!("composer-dismiss"),
                    Box::new(cx.listener(move |this, _, _, cx| {
                        this.workspace
                            .update(cx, |ws, cx| ws.bot_clear_error(&id, cx))
                    })) as Click,
                )),
                true,
                cx,
            )
        });
        let hello = empty.then(|| self.hello(bot, cx));
        let composer = self.composer(bot, cx);
        v_flex()
            .id("bot-chat")
            .test_support()
            .flex_1()
            .min_h_0()
            .children(chats)
            .children(conflict_banner)
            .children(offline_banner)
            .children(error_banner)
            .children(strip)
            .child(
                v_flex()
                    .id("bot-messages")
                    .test_support()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.chat_scroll)
                    .items_center()
                    .px(px(20.))
                    .py(px(16.))
                    .child(
                        v_flex()
                            .w_full()
                            .max_w(px(CHAT_W))
                            .gap(px(12.))
                            .children(hello)
                            .children(messages),
                    ),
            )
            .child(composer)
            .into_any_element()
    }

    /// What an empty chat says: the bot, big, and what to do.
    fn hello(&self, bot: &Bot, cx: &mut Context<Self>) -> AnyElement {
        if bot.link.is_some() {
            return self.chat_app_hello(bot, cx);
        }
        let theme = cx.theme();
        let line = match bot.platform {
            Platform::Trek => t!("bot-hello-trek", bot = &bot.name),
            Platform::Telegram => t!("bot-hello-telegram", bot = &bot.name),
            Platform::GrokBot if bot.replies.is_some() => {
                t!("bot-hello-grok-replies", bot = &bot.name)
            }
            Platform::GrokBot => t!("bot-hello-grok", bot = &bot.name),
            Platform::MausBot => t!("bot-hello-mausbot", bot = &bot.name),
            _ => t!("bot-hello-other", bot = &bot.name),
        };
        v_flex()
            .id("bot-hello")
            .test_support()
            .w_full()
            .pt(px(60.))
            .items_center()
            .gap(px(10.))
            .child(portrait(&bot.avatar(), 126., Mood::Idle, 0))
            .child(
                div()
                    .text_size(px(text::HEADING))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(bot.name.clone()),
            )
            .child(
                div()
                    .max_w(px(380.))
                    .text_center()
                    .text_size(px(text::BODY))
                    .text_color(theme.muted_foreground)
                    .child(line),
            )
            .into_any_element()
    }

    fn composer(&self, bot: &Bot, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let caps = bot.platform.capabilities();
        let paused = bot.paused && bot.platform != Platform::Trek;
        let busy = self.workspace.read(cx).bots.busy.contains(&bot.id);
        let fresh = self.fresh.contains(&bot.id);
        // A chat app's bot writes in a chat: with none yet, there's nowhere to write, and the
        // page shows how to pair instead.
        if bot.platform == Platform::Telegram && self.conversation_of(bot, cx).is_none() {
            return div().into_any_element();
        }
        let blocked = paused;
        let picker = match bot.platform {
            Platform::Trek => self.model_picker(bot, cx),
            _ => platform_chip(bot, cx),
        };
        let send_words: String = if bot.platform == Platform::GrokBot {
            t!("settings-project-action-run")
        } else {
            t!("keys-send")
        };
        v_flex()
            .flex_none()
            .items_center()
            .px(px(20.))
            .pb(px(16.))
            .child(
                v_flex()
                    .id("bot-composer")
                    .test_support()
                    .w_full()
                    .max_w(px(CHAT_W))
                    .p(px(10.))
                    .gap(px(8.))
                    .rounded(px(radius::CARD))
                    .border_1()
                    .border_color(theme.foreground.opacity(0.09))
                    .bg(theme.background)
                    .shadow_sm()
                    .when(paused, |el| {
                        el.child(
                            h_flex()
                                .gap(px(8.))
                                .px(px(4.))
                                .child(
                                    div()
                                        .flex_1()
                                        .text_size(px(text::LABEL))
                                        .text_color(theme.muted_foreground)
                                        .child(t!("bot-is-paused", bot = &bot.name)),
                                )
                                .child(
                                    Button::new("bot-resume")
                                        .xsmall()
                                        .outline()
                                        .label(t!("sidebar-resume"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.control(Control::Resume, cx)
                                        })),
                                ),
                        )
                    })
                    .when(fresh, |el| {
                        el.child(
                            div()
                                .px(px(4.))
                                .text_size(px(text::LABEL))
                                .text_color(theme.muted_foreground)
                                .child(t!("bot-next-new-thread")),
                        )
                    })
                    .when(!self.files.is_empty(), |el| {
                        el.child(h_flex().gap(px(6.)).flex_wrap().children(
                            self.files.iter().enumerate().map(|(i, f)| {
                                let name = f
                                    .file_name()
                                    .map(|n| n.to_string_lossy().to_string())
                                    .unwrap_or_default();
                                Button::new(("bot-file", i))
                                    .xsmall()
                                    .ghost()
                                    .label(name)
                                    .icon(Icon::new(crate::assets::Lucide::X))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if i < this.files.len() {
                                            this.files.remove(i);
                                        }
                                        cx.notify();
                                    }))
                            }),
                        ))
                    })
                    .child(
                        div()
                            .id("bot-message-input")
                            .test_support()
                            .px(px(4.))
                            .text_size(px(text::BODY))
                            .child(
                                Textarea::new(&self.fields.message)
                                    .aria_label(ask_words(bot))
                                    .appearance(false)
                                    .text_size(px(text::BODY)),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap(px(4.))
                            .when(caps.attachments.yes(), |el| {
                                el.child(
                                    ui::icon_button(
                                        "bot-attach",
                                        crate::assets::Lucide::Paperclip,
                                        t!("bot-attach-files"),
                                    )
                                    .on_click(cx.listener(
                                        |this, _, window, cx| this.pick_files(window, cx),
                                    )),
                                )
                            })
                            .child(picker)
                            .child(div().flex_1())
                            .child(
                                Button::new("bot-send")
                                    .small()
                                    // Send is ember everywhere (docs/COLOUR.md).
                                    .map(|b| crate::ui::ember_button(b, cx))
                                    .icon(Icon::new(gpui_kit::component::IconName::ArrowUp))
                                    .accessibility_label(send_words.clone())
                                    .tooltip(send_words)
                                    .loading(busy)
                                    .disabled(blocked)
                                    .on_click(
                                        cx.listener(|this, _, window, cx| this.send(window, cx)),
                                    ),
                            ),
                    ),
            )
            .into_any_element()
    }

    /// A Trek bot's agent, model and effort, as the thread composer's pill shows them, with a menu
    /// of the agents it may run on (each with its models) and the efforts.
    fn model_picker(&self, bot: &Bot, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let ws = self.workspace.read(cx);
        let t = bot.trek.clone().unwrap_or_default();
        let agent = t
            .agent
            .as_deref()
            .map(AgentId::from_key)
            .unwrap_or_else(|| ws.draft_prefs.agent.clone());
        let models = ws.models_for(&agent);
        let label = t
            .model
            .as_deref()
            .map(|m| crate::composer::model_name(&models, m))
            .or_else(|| crate::composer::default_model(&models).map(|m| m.name.clone()))
            .unwrap_or_else(|| agent.display_name());
        let effort = t
            .effort
            .as_deref()
            .and_then(Effort::parse)
            .unwrap_or(ws.draft_prefs.effort);
        let shown = t
            .model
            .as_deref()
            .and_then(|m| {
                models
                    .iter()
                    .find(|i| crate::composer::same_model(m, &i.id))
            })
            .or_else(|| crate::composer::default_model(&models))
            .cloned();
        let has_effort = trek_core::catalog::takes_effort(&agent, shown.as_ref());
        let efforts: Vec<Effort> = shown
            .as_ref()
            .map(|m| m.efforts.clone())
            .filter(|e| !e.is_empty())
            .unwrap_or_else(|| vec![Effort::Low, Effort::Medium, Effort::High]);
        let agents: Vec<(AgentId, Vec<(String, String)>)> = ws
            .bot_agents()
            .into_iter()
            .map(|a| {
                let models = ws
                    .models_for(&a)
                    .into_iter()
                    .map(|m| (m.id, m.name))
                    .collect();
                (a, models)
            })
            .collect();
        let me = cx.entity().downgrade();
        let (now_agent, now_model) = (agent.clone(), t.model.clone());
        Button::new("bot-model")
            .ghost()
            .small()
            .child(
                h_flex()
                    .gap(px(6.))
                    .child(ui::agent_glyph(&agent, cx))
                    .child(
                        div()
                            .max_w(px(180.))
                            .truncate()
                            .text_color(theme.foreground.opacity(0.82))
                            .child(label),
                    )
                    .when(has_effort, |el| {
                        el.child(
                            h_flex()
                                .gap(px(5.))
                                .child(crate::composer::look::effort_bars(effort, cx))
                                .child(
                                    div()
                                        .text_color(theme.muted_foreground)
                                        .child(crate::composer::pickers::effort_name(effort)),
                                ),
                        )
                    }),
            )
            .dropdown_menu_with_anchor(Anchor::BottomLeft, move |mut menu, window, cx| {
                for (a, models) in &agents {
                    let (me, a2, models) = (me.clone(), a.clone(), models.clone());
                    let on = *a == now_agent;
                    let now_model = now_model.clone();
                    menu = menu.submenu(a.display_name(), window, cx, move |mut sub, _, _| {
                        let (me1, a1) = (me.clone(), a2.clone());
                        sub = sub.item(
                            PopupMenuItem::new(t!("bot-default-model"))
                                .checked(on && now_model.is_none())
                                .on_click(move |_, _, cx| {
                                    let _ = me1.update(cx, |this, cx| {
                                        this.set_prefs(Some(a1.clone()), None, Some(effort), cx)
                                    });
                                }),
                        );
                        for (id, name) in &models {
                            let (me, a3, id2) = (me.clone(), a2.clone(), id.clone());
                            sub = sub.item(
                                PopupMenuItem::new(name.clone())
                                    .checked(on && now_model.as_deref() == Some(id.as_str()))
                                    .on_click(move |_, _, cx| {
                                        let _ = me.update(cx, |this, cx| {
                                            this.set_prefs(
                                                Some(a3.clone()),
                                                Some(id2.clone()),
                                                Some(effort),
                                                cx,
                                            )
                                        });
                                    }),
                            );
                        }
                        sub
                    });
                }
                if has_effort {
                    menu = menu.separator().label(t!("composer-model-effort"));
                    for e in &efforts {
                        let (me, e2, a2, m2) =
                            (me.clone(), *e, now_agent.clone(), now_model.clone());
                        menu = menu.item(
                            PopupMenuItem::new(crate::composer::pickers::effort_name(*e))
                                .checked(*e == effort)
                                .on_click(move |_, _, cx| {
                                    let _ = me.update(cx, |this, cx| {
                                        this.set_prefs(Some(a2.clone()), m2.clone(), Some(e2), cx)
                                    });
                                }),
                        );
                    }
                }
                menu
            })
            .into_any_element()
    }

    // ---------- drawing: side by side ----------

    fn board(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let bots = self.board_bots(cx);
        // Each column's composer, made the first time it shows.
        for b in &bots {
            if !self.columns.contains_key(&b.id) {
                let name = b.name.clone();
                let state = cx.new(|cx| {
                    InputState::new(window, cx).placeholder(t!("bot-ask-bot", bot = name))
                });
                let id = b.id.clone();
                self._subs.push(cx.subscribe_in(
                    &state,
                    window,
                    move |this, _, e: &InputEvent, window, cx| {
                        if matches!(e, InputEvent::PressEnter { .. }) {
                            this.send_column(&id, window, cx);
                        }
                    },
                ));
                self.columns.insert(b.id.clone(), state);
            }
        }
        let theme = cx.theme().clone();
        let needing = self.workspace.read(cx).threads_calling();
        let mut columns: Vec<AnyElement> = vec![];
        for (i, bot) in bots.iter().enumerate() {
            let status = self.workspace.read(cx).bot_status(bot, &needing);
            let mood = portrait::mood(bot, status, self.workspace.read(cx));
            let messages = self.messages(bot, true, cx);
            let empty = messages.is_empty();
            let input = self.columns.get(&bot.id).cloned();
            let (pick, send) = (bot.id.clone(), bot.id.clone());
            let paused = bot.paused && bot.platform != Platform::Trek;
            columns.push(
                v_flex()
                    .id(("bot-column", i))
                    .test_support()
                    .flex_1()
                    .flex_basis(px(0.))
                    .min_w(px(200.))
                    .overflow_hidden()
                    .h_full()
                    .rounded(px(radius::CARD))
                    .border_1()
                    .border_color(theme.foreground.opacity(0.07))
                    .bg(theme.background)
                    .child(
                        h_flex()
                            .id(("bot-column-head", i))
                            .test_support()
                            .flex_none()
                            .px(px(12.))
                            .py(px(10.))
                            .gap(px(9.))
                            .cursor_pointer()
                            .border_b_1()
                            .border_color(theme.foreground.opacity(0.05))
                            .child(portrait(&bot.avatar(), 34., mood, 0))
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(px(text::BODY))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(bot.name.clone()),
                                    )
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(to_rems(text::META))
                                            .text_color(theme.muted_foreground)
                                            .child(bot.role()),
                                    ),
                            )
                            .when(status.said(), |el| {
                                el.child(state_chip(bot, status, mood, cx))
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.board = false;
                                this.pick(pick.clone(), cx);
                            })),
                    )
                    .child(
                        v_flex()
                            .id(("bot-column-messages", i))
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .px(px(12.))
                            .py(px(10.))
                            .gap(px(9.))
                            .when(empty, |el| {
                                el.child(
                                    div()
                                        .pt(px(20.))
                                        .text_center()
                                        .text_size(px(text::LABEL))
                                        .text_color(theme.muted_foreground)
                                        .child(t!("bot-hello-other", bot = &bot.name)),
                                )
                            })
                            .children(messages),
                    )
                    .child(
                        h_flex()
                            .flex_none()
                            .m(px(8.))
                            .pl(px(4.))
                            .gap(px(4.))
                            .rounded(px(radius::CARD))
                            .border_1()
                            .border_color(theme.foreground.opacity(0.09))
                            .children(input.map(|s| {
                                div().flex_1().min_w_0().overflow_hidden().child(
                                    Input::new(&s).appearance(false).small().disabled(paused),
                                )
                            }))
                            .child(
                                Button::new(("bot-column-send", i))
                                    .xsmall()
                                    .ghost()
                                    .icon(Icon::new(gpui_kit::component::IconName::ArrowUp))
                                    .accessibility_label(t!("bot-send-to", bot = &bot.name))
                                    .disabled(paused)
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.send_column(&send, window, cx)
                                    })),
                            ),
                    )
                    .into_any_element(),
            );
        }
        v_flex()
            .id("bots-board")
            .test_support()
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(theme.foreground.opacity(0.02))
            .child(
                h_flex()
                    .flex_none()
                    .h(px(44.))
                    .px(px(14.))
                    .gap(px(8.))
                    .child(
                        ui::icon_button(
                            "bot-board",
                            crate::assets::Lucide::Columns2,
                            t!("bot-board-back"),
                        )
                        .selected(true)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.board = false;
                            cx.notify();
                        })),
                    )
                    .child(
                        div()
                            .text_size(px(text::TITLE))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(t!("bot-board")),
                    )
                    .when(!self.narrow(), |el| {
                        el.child(
                            div()
                                .text_size(px(text::LABEL))
                                .text_color(theme.muted_foreground)
                                .child(t!("bot-board-note")),
                        )
                    }),
            )
            .child(
                h_flex()
                    .id("bots-board-columns")
                    .flex_1()
                    .min_h_0()
                    .overflow_x_scroll()
                    .px(px(14.))
                    .pb(px(14.))
                    .gap(px(12.))
                    .children(columns),
            )
            .into_any_element()
    }

    // ---------- drawing: settings ----------

    /// A Grok Bot routine's Replies: where its answers come back through, and what to paste into
    /// the routine so it sends them (docs/bot-replies.md).
    fn replies_section(&self, bot: &Bot, cx: &mut Context<Self>) -> Vec<AnyElement> {
        use trek_core::bots::reply;
        let theme = cx.theme().clone();
        let mut out = vec![section(t!("bot-replies"), cx)];
        let id = bot.id.clone();
        match &bot.replies {
            Some(relay) => out.push(
                div()
                    .id("bot-replies")
                    .test_support()
                    .child(control_row(
                        t!("bot-replies-on"),
                        t!("bot-replies-on-note", relay = reply::host(relay)),
                        Button::new("bot-replies-off")
                            .small()
                            .outline()
                            .label(t!("bot-muse-turn-off"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.workspace
                                    .update(cx, |ws, cx| ws.bot_replies_off(&id, cx));
                            }))
                            .into_any_element(),
                        cx,
                    ))
                    .into_any_element(),
            ),
            None => {
                out.push(caption(t!("bot-replies-why"), cx));
                out.push(field_row(
                    t!("bot-relay"),
                    div()
                        .id("bot-replies-relay")
                        .test_support()
                        .child(self.fields.relay.view(t!("bot-relay")))
                        .into_any_element(),
                    cx,
                ));
                out.push(caption(t!("bot-relay-note"), cx));
                // The error wraps beside the button: a long one (the relay's address it wants)
                // stays inside the sheet, however narrow.
                out.push(
                    h_flex()
                        .w_full()
                        .items_start()
                        .gap(px(10.))
                        .child(
                            Button::new("bot-replies-on")
                                .small()
                                .primary()
                                .label(t!("bot-replies-turn-on"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let relay = this.fields.relay.value(cx);
                                    let result = this
                                        .workspace
                                        .update(cx, |ws, cx| ws.bot_replies_on(&id, &relay, cx));
                                    this.replies_error = result.err();
                                    cx.notify();
                                })),
                        )
                        .children(self.replies_error.clone().map(|e| {
                            div()
                                .id("bot-replies-error")
                                .test_support()
                                .flex_1()
                                .min_w_0()
                                .pt(px(2.))
                                .text_size(px(text::LABEL))
                                .text_color(crate::palette::failed(cx))
                                .child(e.shown().into_owned())
                        }))
                        .into_any_element(),
                );
            }
        }
        let how = reply::instructions();
        let copy = how.clone();
        out.push(
            h_flex()
                .w_full()
                .flex_none()
                .gap(px(10.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(text::LABEL))
                        .text_color(theme.muted_foreground)
                        .child(t!("bot-replies-paste")),
                )
                .child(
                    Button::new("bot-replies-copy")
                        .small()
                        .outline()
                        .label(t!("connections-copy"))
                        .on_click(move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()))
                        }),
                )
                .into_any_element(),
        );
        // All of it, growing with its text (the sheet scrolls): a box of its own that scrolled
        // inside the sheet cut its last lines off with nothing saying there was more.
        out.push(
            div()
                .id("bot-replies-instructions")
                .test_support()
                .flex_none()
                .w_full()
                .p(px(10.))
                .rounded(px(radius::CARD))
                .bg(theme.foreground.opacity(0.04))
                .text_size(to_rems(text::META))
                .font_family(theme.mono_font_family.clone())
                .child(how)
                .into_any_element(),
        );
        out
    }

    fn settings_sheet(&mut self, bot: &Bot, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let caps = bot.platform.capabilities();
        let trek = bot.platform == Platform::Trek;
        let (conflict, busy, entries) = {
            let ws = self.workspace.read(cx);
            (
                ws.bots.conflicts.get(&bot.id).copied(),
                ws.bots.busy.contains(&bot.id),
                ws.bots
                    .log(&bot.id)
                    .map(|l| l.recent_activity(activity::MOST))
                    .unwrap_or_default(),
            )
        };
        let mut body: Vec<AnyElement> = vec![];
        // Who it is: its picture, name and role.
        let picker = self.avatar_picker(Some(bot.id.clone()), &bot.avatar(), cx);
        body.push(
            v_flex()
                .gap(px(10.))
                .child(
                    h_flex()
                        .gap(px(14.))
                        .child(portrait(&bot.avatar(), 88., Mood::Idle, 0))
                        .child(
                            v_flex()
                                .min_w_0()
                                .child(
                                    div()
                                        .text_size(px(text::HEADING))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(bot.name.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(text::LABEL))
                                        .text_color(theme.muted_foreground)
                                        .child(match bot.platform {
                                            Platform::Trek => t!("bot-of-trek"),
                                            Platform::Muse => bot.role(),
                                            p => t!("bot-on-platform", platform = p.label()),
                                        }),
                                ),
                        ),
                )
                .child(picker)
                .into_any_element(),
        );
        if caps.edit_name.yes() {
            body.push(field_row(
                t!("managers-key-name"),
                self.fields.name.view(t!("managers-key-name")),
                cx,
            ));
        }
        if trek {
            body.push(field_row(
                t!("bot-role"),
                self.fields.role.view(t!("bot-role")),
                cx,
            ));
        }
        if caps.edit_instructions.yes() {
            body.push(field_row(
                if trek {
                    t!("bot-instructions")
                } else {
                    t!("context-instructions")
                },
                self.fields.instructions.view(t!("context-instructions")),
                cx,
            ));
        }
        if caps.edit_model.yes() && !trek {
            body.push(field_row(
                t!("settings-general-model"),
                self.fields.model.view(t!("settings-general-model")),
                cx,
            ));
        }
        if caps.edit_profile.yes() {
            body.push(field_row(
                t!("bot-description"),
                self.fields.description.view(t!("bot-description")),
                cx,
            ));
            body.push(field_row(
                t!("bot-short"),
                self.fields.short.view(t!("bot-short")),
                cx,
            ));
            body.push(field_row(
                t!("palette-commands"),
                self.fields.commands.view(t!("palette-commands")),
                cx,
            ));
        }
        if let Some(t) = &bot.trek {
            let next = t
                .schedule
                .and_then(|s| s.next_ms(t.last_run.unwrap_or(bot.created)));
            let when = match (t.schedule, next, bot.paused) {
                (None, _, _) => t!("bot-schedule-none"),
                (Some(_), _, true) => t!("bot-schedule-paused"),
                (Some(_), Some(n), false) => t!("bot-schedule-next", when = next_words(n)),
                (Some(s), None, false) => schedule_words(s),
            };
            body.push(section(t!("bot-schedule"), cx));
            body.push(field_row(
                t!("bot-digest-when"),
                self.fields.schedule.view(t!("bot-schedule")),
                cx,
            ));
            body.push(caption(when, cx));
            body.push(field_row(
                t!("bot-routine-then"),
                self.fields.routine.view(t!("bot-routine")),
                cx,
            ));
        }
        let editable = [
            caps.edit_name,
            caps.edit_instructions,
            caps.edit_model,
            caps.edit_profile,
        ]
        .iter()
        .any(|c| c.yes());
        let remote = matches!(
            bot.platform,
            Platform::Telegram | Platform::Manus | Platform::MausBot
        );
        let rid = bot.id.clone();
        body.push(
            h_flex()
                .w_full()
                .items_start()
                .gap(px(8.))
                .when(editable, |el| {
                    el.child(
                        Button::new("bot-save")
                            .small()
                            .primary()
                            .label(if remote {
                                t!("bot-save-to", platform = bot.platform.label())
                            } else {
                                t!("connections-save")
                            })
                            .loading(self.saving)
                            .on_click(cx.listener(|this, _, _, cx| this.save(cx))),
                    )
                })
                .when(remote, |el| {
                    el.child(
                        Button::new("bot-reload")
                            .small()
                            .outline()
                            .label(t!("bot-read-from", platform = bot.platform.label()))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.filled_for = None;
                                this.workspace
                                    .update(cx, |ws, cx| ws.bot_refresh_config(&rid, cx));
                            })),
                    )
                })
                .when_some(self.note.clone(), |el, (n, bad)| {
                    el.child(
                        div()
                            .id("bot-config-note")
                            .test_support()
                            .flex_1()
                            .min_w_0()
                            .pt(px(2.))
                            .text_size(px(text::LABEL))
                            .text_color(if bad {
                                crate::palette::failed(cx)
                            } else {
                                theme.muted_foreground
                            })
                            .child(n),
                    )
                })
                .into_any_element(),
        );
        if bot.link.is_some() {
            let chat_app = self.chat_app_section(bot, cx);
            body.extend(chat_app);
        }
        if bot.platform == Platform::GrokBot {
            let replies = self.replies_section(bot, cx);
            body.extend(replies);
        }
        if bot.platform == Platform::Muse {
            let control = self.muse_control_section(bot, cx);
            body.extend(control);
        }
        // Controls.
        if trek {
            let access = self.access_section(bot, cx);
            body.extend(access);
            let events = self.events_section(bot, cx);
            body.extend(events);
            let memory = self.memory_section(bot, cx);
            body.extend(memory);
            let reached = self.reached_section(bot, cx);
            body.extend(reached);
        }
        body.push(section(t!("bot-controls"), cx));
        if let Some(t) = &bot.trek {
            let lead_id = bot.id.clone();
            body.push(control_row(
                t!("bot-lead"),
                t!("bot-lead-note"),
                Switch::new("bot-lead")
                    .checked(t.lead)
                    .small()
                    .on_click(cx.listener(move |this, on: &bool, _, cx| {
                        let on = *on;
                        this.workspace
                            .update(cx, |ws, cx| ws.bot_mark_lead(&lead_id, on, cx));
                    }))
                    .into_any_element(),
                cx,
            ));
        }
        if caps.run_now.yes() {
            body.push(control_row(
                t!("bot-run-now"),
                if bot.platform == Platform::GrokBot && bot.replies.is_some() {
                    t!("bot-run-now-replies")
                } else if bot.platform == Platform::GrokBot {
                    t!("bot-run-now-grok")
                } else {
                    t!("bot-run-now-trek")
                },
                Button::new("bot-run-now")
                    .small()
                    .outline()
                    .icon(Icon::new(crate::assets::Lucide::Play))
                    .label(t!("bot-run-now"))
                    .loading(busy)
                    .on_click(cx.listener(|this, _, _, cx| this.control(Control::RunNow, cx)))
                    .into_any_element(),
                cx,
            ));
        }
        if let Some(webhook) = conflict {
            body.push(control_row(
                t!("bot-take-over"),
                if webhook {
                    t!("bot-take-over-webhook")
                } else {
                    t!("bot-take-over-other")
                },
                Button::new("bot-take-over")
                    .small()
                    .outline()
                    .label(t!("bot-take-over"))
                    .on_click(cx.listener(|this, _, _, cx| this.control(Control::TakeOver, cx)))
                    .into_any_element(),
                cx,
            ));
        }
        if caps.pause.yes() {
            body.push(control_row(
                if bot.paused {
                    t!("sidebar-paused")
                } else {
                    t!("bot-pause")
                },
                bot.platform.pause_means().shown().into_owned(),
                Button::new("bot-pause")
                    .small()
                    .outline()
                    .icon(Icon::new(if bot.paused {
                        crate::assets::Lucide::Play
                    } else {
                        crate::assets::Lucide::Pause
                    }))
                    .label(if bot.paused {
                        t!("sidebar-resume")
                    } else {
                        t!("bot-pause")
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        let paused = this.selected(cx).is_some_and(|b| b.paused);
                        this.control(
                            if paused {
                                Control::Resume
                            } else {
                                Control::Pause
                            },
                            cx,
                        )
                    }))
                    .into_any_element(),
                cx,
            ));
        }
        if bot.platform == Platform::GrokBot {
            let link = trek_core::bots::grok_bot::deep_link(bot.remote_id.as_deref(), "");
            body.push(control_row(
                t!("bot-open-grok"),
                t!("bot-open-grok-note"),
                Button::new("bot-open-grok")
                    .small()
                    .outline()
                    .label(t!("settings-open"))
                    .on_click(move |_, _, cx| cx.open_url(&link))
                    .into_any_element(),
                cx,
            ));
        }
        let id = bot.id.clone();
        body.push(control_row(
            t!("settings-remove"),
            if trek {
                t!("bot-remove-trek")
            } else if bot.platform == Platform::Muse {
                t!("bot-remove-muse")
            } else {
                t!("bot-remove-other")
            },
            {
                let asking = self.confirm_remove.as_deref() == Some(bot.id.as_str());
                Button::new("bot-remove")
                    .small()
                    .outline()
                    .when(asking, |b| b.danger())
                    .label(if asking {
                        t!("bot-remove-sure")
                    } else {
                        t!("settings-remove")
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        // Asked once: the second press removes it.
                        if this.confirm_remove.as_deref() != Some(id.as_str()) {
                            this.confirm_remove = Some(id.clone());
                            cx.notify();
                            return;
                        }
                        this.confirm_remove = None;
                        this.filled_for = None;
                        this.settings = false;
                        this.workspace.update(cx, |ws, cx| ws.bot_remove(&id, cx));
                    }))
                    .into_any_element()
            },
            cx,
        ));
        // What it did.
        body.extend(self.activity(&entries, cx));
        div()
            .id("bot-settings-layer")
            .absolute()
            .inset_0()
            // Muse's page stays in use beside its settings.
            .when(bot.platform != Platform::Muse, |el| {
                el.child(
                    div()
                        .id("bot-settings-scrim")
                        .absolute()
                        .inset_0()
                        .bg(black().opacity(0.18))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.settings = false;
                            cx.notify();
                        })),
                )
            })
            .child(
                v_flex()
                    .id("bot-settings")
                    .test_support()
                    .occlude()
                    .absolute()
                    .top_0()
                    .right_0()
                    .bottom_0()
                    .w(self.settings_width(bot))
                    .max_w_full()
                    .bg(theme.background)
                    .border_l_1()
                    .border_color(theme.foreground.opacity(0.08))
                    .shadow_lg()
                    .child(
                        h_flex()
                            .flex_none()
                            .h(px(48.))
                            .px(px(18.))
                            .border_b_1()
                            .border_color(theme.foreground.opacity(0.06))
                            .child(
                                div()
                                    .flex_1()
                                    .text_size(px(text::TITLE))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(t!("settings-title")),
                            )
                            .child(
                                ui::icon_button(
                                    "bot-settings-close",
                                    crate::assets::Lucide::X,
                                    t!("palette-close"),
                                )
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.settings = false;
                                        cx.notify();
                                    },
                                )),
                            ),
                    )
                    .child(
                        v_flex()
                            .id("bot-settings-body")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .px(px(18.))
                            .py(px(16.))
                            .gap(px(14.))
                            .children(body),
                    ),
            )
            .into_any_element()
    }

    /// Trek's characters to pick from, and a picture of your own. `id`: the bot it's for (none:
    /// the one being hired).
    fn avatar_picker(
        &self,
        id: Option<String>,
        now: &Avatar,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let narrow = self.narrow();
        let mut row = h_flex()
            .id("bot-avatars")
            .test_support()
            .gap(px(if narrow { 0. } else { 2. }))
            .justify_between();
        // Another character keeps the outfit of the one before: dressed, or plain.
        let (current, dressed) = match now {
            Avatar::Pal(n) => {
                let (n, dressed) = Avatar::look(*n);
                (Some(n), dressed)
            }
            Avatar::Image(_) => (None, true),
        };
        let ring = |on: bool| {
            if on {
                theme.foreground
            } else {
                transparent_black()
            }
        };
        for n in 1..=PALS {
            let choice = Avatar::dress(n, dressed);
            let id = id.clone();
            row = row.child(
                div()
                    .id(("bot-avatar", n as usize))
                    .test_support()
                    .role(Role::Button)
                    .aria_label(cast::CAST[n as usize - 1].name())
                    .p(px(2.))
                    .rounded(px(radius::CARD))
                    .cursor_pointer()
                    .border_2()
                    .border_color(ring(current == Some(n)))
                    .hover(|s| s.bg(theme.foreground.opacity(0.05)))
                    .child(portrait(
                        &choice,
                        if narrow { 30. } else { 38. },
                        Mood::Idle,
                        0,
                    ))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.set_avatar(id.as_deref(), choice.clone(), cx)
                    })),
            );
        }
        let mut below = h_flex().gap(px(6.)).flex_wrap();
        if let Some(n) = current {
            let who = &cast::CAST[n as usize - 1];
            for (i, (label, on)) in [(t!("bot-wears-plain"), false), (who.wears(), true)]
                .into_iter()
                .enumerate()
            {
                let id = id.clone();
                let choice = Avatar::dress(n, on);
                below = below.child(
                    h_flex()
                        .id(("bot-outfit", i))
                        .test_support()
                        .role(Role::Button)
                        .aria_label(label.clone())
                        .pl(px(6.))
                        .pr(px(10.))
                        .py(px(3.))
                        .gap(px(6.))
                        .rounded(px(radius::CARD))
                        .cursor_pointer()
                        .border_2()
                        .border_color(ring(on == dressed))
                        .hover(|s| s.bg(theme.foreground.opacity(0.05)))
                        .child(avatar_of(&choice, 30.))
                        .child(div().text_size(px(text::LABEL)).child(label))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.set_avatar(id.as_deref(), choice.clone(), cx)
                        })),
                );
            }
        }
        let target = id.clone();
        let old = now.clone();
        below = below
            .child(
                Button::new("bot-shuffle")
                    .small()
                    .ghost()
                    .label(t!("bot-shuffle"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let start = uuid::Uuid::new_v4().as_bytes()[0];
                        let bots = &this.workspace.read(cx).bots.bots;
                        let looks: Vec<Avatar> = (0..2 * PALS)
                            .map(|i| (start % (2 * PALS) + i) % (2 * PALS))
                            .map(|v| Avatar::dress(v % PALS + 1, v < PALS))
                            .filter(|a| *a != old)
                            .collect();
                        // One no other bot has, while there is one.
                        let choice = looks
                            .iter()
                            .find(|a| !bots.iter().any(|b| b.avatar() == **a))
                            .unwrap_or(&looks[0])
                            .clone();
                        this.set_avatar(target.as_deref(), choice, cx)
                    })),
            )
            .child(
                Button::new("bot-avatar-image")
                    .small()
                    .ghost()
                    .selected(matches!(now, Avatar::Image(_)))
                    .icon(Icon::new(crate::assets::Lucide::ImagePlus))
                    .label(t!("bot-picture-yours"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.pick_picture(id.clone(), window, cx)
                    })),
            );
        v_flex()
            .gap(px(8.))
            .child(row)
            .child(below)
            .into_any_element()
    }

    // ---------- drawing: hire, connect, empty ----------

    /// What the role picked needs to be given, and what it starts on.
    fn hire_uses(&self, role: &'static Job, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let Some(access) = self.hiring.as_ref().map(|h| h.access.clone()) else {
            return vec![];
        };
        let ws = self.workspace.read(cx);
        // Each one's name in its session, what the owner sees, and a line about it.
        let offered: Vec<(String, String, String)> = match role.uses {
            Uses::Nothing => return vec![],
            Uses::Career => (trek_core::desk::SERVERS.into_iter())
                .filter(|s| *s != trek_core::desk::PROFILE || ws.github_ready())
                .map(|s| {
                    (
                        s.to_string(),
                        trek_core::bots::access::shown_name(s).shown().into_owned(),
                        desk::what(s),
                    )
                })
                .collect(),
            Uses::Mail => (ws.bot_connections_offered().into_iter())
                .filter(|o| (o.kind).is_some_and(|(id, _)| id == trek_core::desk::mail::KIND))
                .map(|o| {
                    let account = o.account.clone().unwrap_or_else(|| o.shown.clone());
                    (o.name, account, t!("bot-connection-mail"))
                })
                .collect(),
        };
        let mail = role.uses == Uses::Mail;
        let mut out: Vec<AnyElement> = vec![];
        if offered.is_empty() {
            out.push(
                h_flex()
                    .id("hire-no-mail")
                    .test_support()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(caption(t!("bot-mail-none"), cx))
                    .child(
                        Button::new("hire-add-mail")
                            .xsmall()
                            .outline()
                            .label(t!("bot-mail-add"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.workspace.update(cx, |ws, cx| {
                                    ws.navigate(Route::Settings(SettingsPage::Connections), cx)
                                })
                            })),
                    )
                    .into_any_element(),
            );
        } else {
            let all: Vec<String> = offered.iter().map(|(name, ..)| name.clone()).collect();
            let rows: Vec<AnyElement> = (offered.into_iter().enumerate())
                .map(|(i, (name, title, note))| {
                    let on = access.has(ws.conn(&name));
                    let others = all.clone();
                    div()
                        .px(px(10.))
                        .py(px(8.))
                        .when(i > 0, |el| {
                            el.border_t_1().border_color(theme.foreground.opacity(0.06))
                        })
                        .child(control_row(
                            title,
                            note,
                            Switch::new(("hire-use", i))
                                .checked(on)
                                .small()
                                .on_click(cx.listener(move |this, on: &bool, _, cx| {
                                    if let Some(h) = this.hiring.as_mut() {
                                        // One inbox is watched, so it's clear which.
                                        for other in others.iter().filter(|_| mail && *on) {
                                            h.access.set(other, false);
                                        }
                                        h.access.set(&name, *on);
                                        h.error = None;
                                    }
                                    cx.notify();
                                }))
                                .into_any_element(),
                            cx,
                        ))
                        .into_any_element()
                })
                .collect();
            out.push(
                v_flex()
                    .id("hire-uses")
                    .test_support()
                    .rounded(px(radius::CARD))
                    .border_1()
                    .border_color(theme.foreground.opacity(0.08))
                    .children(rows)
                    .into_any_element(),
            );
        }
        let mut all = vec![field_row(
            if mail {
                t!("bot-mail-inbox")
            } else {
                t!("bot-can-use")
            },
            v_flex().w_full().children(out).into_any_element(),
            cx,
        )];
        if mail {
            all.push(field_row(
                t!("bot-starts-on-mail"),
                v_flex()
                    .id("hire-names")
                    .test_support()
                    .w_full()
                    .gap(px(8.))
                    .children(self.event_name_rows(cx))
                    .into_any_element(),
                cx,
            ));
        }
        all
    }

    fn hire_view(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let Some(hiring) = self.hiring.as_ref() else {
            return div().into_any_element();
        };
        let picked = hiring.role.map(|r| r.key);
        let role = hiring.role;
        let now = hiring.avatar.clone();
        let agent = hiring.agent.clone();
        let schedule = hiring.schedule;
        let folder = hiring.folder.clone();
        let error = hiring.error.clone();
        let mut body: Vec<AnyElement> = vec![];
        let narrow = self.narrow();
        body.push(
            h_flex()
                .gap(px(8.))
                .children(self.list_button(cx))
                .child(
                    div()
                        .text_size(px(text::DISPLAY_S))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(t!("bot-new")),
                )
                .into_any_element(),
        );
        body.push(caption(t!("bot-new-note"), cx));
        let roles: Vec<AnyElement> = ROLES
            .iter()
            .map(|r| {
                let on = picked == Some(r.key);
                v_flex()
                    .id(SharedString::from(format!("hire-role-{}", r.key)))
                    .test_support()
                    .role(Role::Button)
                    .aria_label(t!(
                        "bot-role-line",
                        role = r.title().shown(),
                        note = r.blurb().shown()
                    ))
                    .map(|el| match narrow {
                        true => el.w_full(),
                        false => el.w(px(184.)),
                    })
                    .p(px(12.))
                    .gap(px(6.))
                    .rounded(px(radius::CARD))
                    .border_1()
                    .border_color(if on {
                        theme.foreground.opacity(0.55)
                    } else {
                        theme.foreground.opacity(0.08)
                    })
                    .when(on, |el| el.bg(theme.foreground.opacity(0.04)))
                    .cursor_pointer()
                    .hover(|s| s.bg(theme.foreground.opacity(0.035)))
                    .child(
                        h_flex().gap(px(8.)).child(pal_image(r.pal, 36.)).child(
                            div()
                                .text_size(px(text::BODY))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(r.title().shown().into_owned()),
                        ),
                    )
                    .child(
                        div()
                            .text_size(px(text::LABEL))
                            .text_color(theme.muted_foreground)
                            .child(r.blurb().shown().into_owned()),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| this.hire_role(r, window, cx)))
                    .into_any_element()
            })
            .collect();
        body.push(
            h_flex()
                .id("hire-roles")
                .items_start()
                .flex_wrap()
                .gap(px(8.))
                .children(roles)
                .into_any_element(),
        );
        if let Some(role) = role {
            let picker = self.avatar_picker(None, &now, cx);
            body.push(section(t!("bot-character"), cx));
            body.push(
                h_flex()
                    .when(narrow, |el| el.flex_wrap())
                    .gap(px(14.))
                    .child(portrait(&now, 88., Mood::Idle, 0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .when(narrow, |el| el.min_w_full())
                            .child(picker),
                    )
                    .into_any_element(),
            );
            body.push(field_row(
                t!("managers-key-name"),
                self.fields.name.view(t!("managers-key-name")),
                cx,
            ));
            body.push(field_row(
                t!("bot-role"),
                self.fields.role.view(t!("bot-role")),
                cx,
            ));
            body.push(field_row(
                t!("bot-instructions"),
                self.fields.instructions.view(t!("bot-instructions")),
                cx,
            ));
            if let Some(folder) = &folder {
                body.push(field_row(
                    t!("bot-works-in"),
                    div()
                        .id("hire-folder")
                        .test_support()
                        .text_size(px(text::BODY))
                        .child(t!(
                            "bot-study-folder",
                            folder = folder
                                .strip_prefix(trek_core::paths::home())
                                .map_or_else(
                                    |_| folder.clone(),
                                    |r| std::path::Path::new("~").join(r)
                                )
                                .display()
                                .to_string()
                        ))
                        .into_any_element(),
                    cx,
                ));
            }
            body.extend(self.hire_uses(role, cx));
            let (ready, label) = {
                let ws = self.workspace.read(cx);
                (
                    ws.bot_agents(),
                    agent.as_ref().map(|a| a.display_name()).unwrap_or_else(|| {
                        t!(
                            "bot-agent-default",
                            agent = ws.draft_prefs.agent.display_name()
                        )
                    }),
                )
            };
            let me = cx.entity().downgrade();
            body.push(field_row(
                t!("bot-runs-on"),
                h_flex()
                    .child(
                        Button::new("hire-agent")
                            .small()
                            .outline()
                            .label(label)
                            .dropdown_menu(move |mut menu, _, _| {
                                for a in &ready {
                                    let (me, a2) = (me.clone(), a.clone());
                                    menu =
                                        menu.item(PopupMenuItem::new(a.display_name()).on_click(
                                            move |_, _, cx| {
                                                let _ = me.update(cx, |this, cx| {
                                                    if let Some(h) = this.hiring.as_mut() {
                                                        h.agent = Some(a2.clone());
                                                    }
                                                    cx.notify();
                                                });
                                            },
                                        ));
                                }
                                menu
                            }),
                    )
                    .into_any_element(),
                cx,
            ));
            if schedule {
                body.push(field_row(
                    t!("bot-runs-alone"),
                    self.fields.schedule.view(t!("bot-schedule")),
                    cx,
                ));
                body.push(field_row(
                    t!("bot-routine-then"),
                    self.fields.routine.view(t!("bot-routine")),
                    cx,
                ));
            }
            let name = self.fields.name.value(cx);
            let name = if name.trim().is_empty() {
                role.name.to_string()
            } else {
                name.trim().to_string()
            };
            body.push(
                h_flex()
                    .gap(px(8.))
                    .pt(px(4.))
                    .child(
                        Button::new("hire-go")
                            .primary()
                            .label(t!("bot-make", bot = name))
                            .on_click(cx.listener(|this, _, window, cx| this.hire(window, cx))),
                    )
                    .when(!schedule, |el| {
                        el.child(
                            Button::new("hire-schedule")
                                .ghost()
                                .small()
                                .icon(Icon::new(crate::assets::Lucide::CalendarClock))
                                .label(t!("bot-make-scheduled"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(h) = this.hiring.as_mut() {
                                        h.schedule = true;
                                    }
                                    cx.notify();
                                })),
                        )
                    })
                    .into_any_element(),
            );
        }
        if let Some(e) = error {
            body.push(
                div()
                    .id("add-error")
                    .test_support()
                    .text_size(px(text::LABEL))
                    .text_color(crate::palette::failed(cx))
                    .child(e)
                    .into_any_element(),
            );
        }
        body.push(
            h_flex()
                .gap(px(6.))
                .mt(px(12.))
                .pt(px(12.))
                .border_t_1()
                .border_color(theme.foreground.opacity(0.06))
                .child(caption(t!("bot-have-one"), cx))
                .child(
                    Button::new("hire-connect")
                        .xsmall()
                        .ghost()
                        .label(if narrow {
                            t!("bot-connect-it")
                        } else {
                            t!("bot-connect-one")
                        })
                        .on_click(
                            cx.listener(|this, _, window, cx| this.start_connecting(window, cx)),
                        ),
                )
                .into_any_element(),
        );
        v_flex()
            .id("bots-hire")
            .test_support()
            .flex_1()
            .min_w_0()
            .h_full()
            .min_h_0()
            .overflow_y_scroll()
            .items_center()
            .child(
                v_flex()
                    .w_full()
                    .max_w(px(640.))
                    .px(self.form_margin())
                    .py(px(26.))
                    .gap(px(12.))
                    .children(body),
            )
            .into_any_element()
    }

    /// Connect › MausBot before its bots are listed: Connect, then the code MausBot shows beside
    /// Allow while Trek waits for it.
    fn mausbot_sign_in_view(&self, adding: &Adding, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        if adding.session.is_some() {
            return div().into_any_element();
        }
        let Some(sign_in) = &adding.signing else {
            let mut note = h_flex().flex_wrap().gap_x(px(10.)).child(
                div()
                    .max_w_full()
                    .child(caption(t!("bot-mausbot-kept"), cx)),
            );
            if let Some(url) = Platform::MausBot.credential_page() {
                note = note.child(ui::web_link(
                    "add-credential-page",
                    t!("bot-mausbot-get"),
                    url.to_string(),
                    cx,
                ));
            }
            return v_flex()
                .gap(px(12.))
                .child(note)
                .child(
                    h_flex().child(
                        Button::new("add-check")
                            .small()
                            .outline()
                            .label(t!("bot-mausbot-connect"))
                            .loading(adding.checking)
                            .on_click(cx.listener(|this, _, _, cx| this.check(cx))),
                    ),
                )
                .into_any_element();
        };
        v_flex()
            .id("add-mausbot-allow")
            .test_support()
            .gap(px(7.))
            .p(px(16.))
            .rounded(px(radius::CARD))
            .border_1()
            .border_color(theme.foreground.opacity(0.09))
            .child(
                div()
                    .text_size(px(text::BODY))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t!("bot-mausbot-allow")),
            )
            .child(caption(t!("bot-mausbot-code"), cx))
            .child(
                div()
                    .id("add-mausbot-code")
                    .test_support()
                    .pt(px(2.))
                    .font_family(theme.mono_font_family.clone())
                    .text_size(px(text::HEADING))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(sign_in.code.clone()),
            )
            .child(
                h_flex()
                    .gap(px(8.))
                    .child(Spinner::new().xsmall().color(crate::palette::working(cx)))
                    .child(caption(t!("bot-mausbot-waiting"), cx)),
            )
            .into_any_element()
    }

    fn connect_view(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let Some(adding) = self.adding.as_ref() else {
            return div().into_any_element();
        };
        let mut body: Vec<AnyElement> = vec![];
        match adding.platform {
            None => {
                body.push(
                    h_flex()
                        .gap(px(8.))
                        .child(
                            ui::icon_button(
                                "add-back",
                                gpui_kit::component::IconName::ChevronLeft,
                                t!("bot-back-to-new"),
                            )
                            .on_click(
                                cx.listener(|this, _, window, cx| this.start_hiring(window, cx)),
                            ),
                        )
                        .child(
                            div()
                                .text_size(px(text::DISPLAY_S))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(t!("bot-connect")),
                        )
                        .into_any_element(),
                );
                body.push(caption(t!("bot-connect-note"), cx));
                for p in Platform::ALL.into_iter().filter(|p| *p != Platform::Trek) {
                    body.push(
                        h_flex()
                            .id(SharedString::from(format!(
                                "add-platform-{}",
                                platform_key(p)
                            )))
                            .test_support()
                            .role(Role::Button)
                            .aria_label(t!(
                                "bot-role-line",
                                role = p.label(),
                                note = p.blurb().shown()
                            ))
                            .gap(px(12.))
                            .px(px(14.))
                            .py(px(10.))
                            .rounded(px(radius::CARD))
                            .border_1()
                            .border_color(theme.foreground.opacity(0.08))
                            .cursor_pointer()
                            .hover(|s| s.bg(theme.foreground.opacity(0.035)))
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap(px(2.))
                                    .child(
                                        div()
                                            .text_size(px(text::BODY))
                                            .font_weight(FontWeight::MEDIUM)
                                            .child(p.label()),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(text::LABEL))
                                            .text_color(theme.muted_foreground)
                                            .child(p.blurb().shown().into_owned()),
                                    ),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if p == Platform::Muse {
                                    return this.add_muse(cx);
                                }
                                if let Some(a) = this.adding.as_mut() {
                                    a.platform = Some(p);
                                    a.error = None;
                                    a.account = None;
                                }
                                cx.notify();
                            }))
                            .into_any_element(),
                    );
                }
            }
            Some(p) => {
                body.push(
                    h_flex()
                        .gap(px(8.))
                        .child(
                            ui::icon_button(
                                "add-back",
                                gpui_kit::component::IconName::ChevronLeft,
                                t!("bot-back-to-platforms"),
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(a) = this.adding.as_mut() {
                                    a.platform = None;
                                    a.account = None;
                                    a.error = None;
                                    a.checking = false;
                                    a.signing = None;
                                    a.session = None;
                                }
                                cx.notify();
                            })),
                        )
                        .child(
                            div()
                                .text_size(px(text::DISPLAY_S))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(t!("bot-connect-platform", platform = p.label())),
                        )
                        .into_any_element(),
                );
                body.push(caption(p.blurb().shown().into_owned(), cx));
                if p == Platform::MausBot {
                    body.push(self.mausbot_sign_in_view(adding, cx));
                } else {
                    if let Some(e) = p.endpoint() {
                        let e = e.shown().into_owned();
                        body.push(field_row(e.clone(), self.fields.endpoint.view(e), cx));
                    }
                    let label = p
                        .credential()
                        .map_or_else(|| t!("bot-credential-label"), |c| c.shown().into_owned());
                    body.push(field_row(label.clone(), self.fields.secret.view(label), cx));
                    let mut note = h_flex().flex_wrap().gap_x(px(10.)).child(
                        div()
                            .max_w_full()
                            .child(caption(t!("bot-credential-note"), cx)),
                    );
                    if let Some(url) = p.credential_page() {
                        note = note.child(ui::web_link(
                            "add-credential-page",
                            t!("bot-credential-page"),
                            url.to_string(),
                            cx,
                        ));
                    }
                    body.push(note.into_any_element());
                    body.push(
                        h_flex()
                            .child(
                                Button::new("add-check")
                                    .small()
                                    .outline()
                                    .label(match p {
                                        Platform::GrokBot | Platform::Telegram => t!("bot-check"),
                                        _ => t!("bot-check-list"),
                                    })
                                    .loading(adding.checking)
                                    .on_click(cx.listener(|this, _, _, cx| this.check(cx))),
                            )
                            .into_any_element(),
                    );
                }
                if let Some(account) = &adding.account {
                    body.push(
                        div()
                            .text_size(px(text::BODY))
                            .font_weight(FontWeight::MEDIUM)
                            .child(account.name.shown().into_owned())
                            .into_any_element(),
                    );
                    if let Some(n) = &account.note {
                        body.push(caption(n.shown().into_owned(), cx));
                    }
                    for (i, r) in account.bots.iter().enumerate() {
                        let on = adding.picked.get(i).copied().unwrap_or(false);
                        body.push(
                            ui::check_row(
                                SharedString::from(format!("add-pick-{i}")),
                                format!("{}  {}", r.name, r.detail),
                                on,
                                false,
                                cx,
                            )
                            .test_support()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(p) =
                                    this.adding.as_mut().and_then(|a| a.picked.get_mut(i))
                                {
                                    *p = !*p;
                                }
                                cx.notify();
                            }))
                            .into_any_element(),
                        );
                    }
                    // A MausBot bot is made in MausBot: with none, there's nothing to add.
                    let named = account.bots.is_empty() && p != Platform::MausBot;
                    if named {
                        body.push(field_row(
                            t!("managers-key-name"),
                            self.fields.name.view(t!("managers-key-name")),
                            cx,
                        ));
                        if p.capabilities().edit_model.yes() {
                            body.push(field_row(
                                t!("settings-general-model"),
                                self.fields.model.view(t!("settings-general-model")),
                                cx,
                            ));
                            if !account.models.is_empty() {
                                body.push(caption(
                                    t!("bot-models", models = short_list(&account.models, 8)),
                                    cx,
                                ));
                            }
                        }
                        if p == Platform::GrokBot {
                            body.push(field_row(
                                t!("bot-grok-id-label"),
                                self.fields.remote.view(t!("bot-grok-id")),
                                cx,
                            ));
                        }
                    }
                    let count = adding.picked.iter().filter(|p| **p).count();
                    if named || !account.bots.is_empty() {
                        body.push(
                            h_flex()
                                .child(
                                    Button::new("add-import")
                                        .small()
                                        .primary()
                                        .label(match account.bots.is_empty() {
                                            true => t!("bot-add"),
                                            false => t!("bot-add-count", count = count),
                                        })
                                        .disabled(!account.bots.is_empty() && count == 0)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.import(window, cx)
                                        })),
                                )
                                .into_any_element(),
                        );
                    }
                }
                if let Some(e) = &adding.error {
                    body.push(
                        div()
                            .id("add-error")
                            .test_support()
                            .text_size(px(text::LABEL))
                            .text_color(crate::palette::failed(cx))
                            .child(e.clone())
                            .into_any_element(),
                    );
                }
            }
        }
        v_flex()
            .id("bot-add-flow")
            .test_support()
            .flex_1()
            .min_w_0()
            .h_full()
            .min_h_0()
            .overflow_y_scroll()
            .items_center()
            .child(
                v_flex()
                    .w_full()
                    .max_w(px(640.))
                    .px(self.form_margin())
                    .py(px(24.))
                    .gap(px(10.))
                    .children(body),
            )
            .into_any_element()
    }

    /// No bots yet: the characters, and an invitation to hire one.
    fn empty(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        // All eight stand in a row on one floor, the two in the middle the biggest and the rest
        // stepping down to the sides, each on a soft shadow of its own. Their places are shares
        // of the row, so a narrow window makes the whole row smaller instead of cutting it off.
        let row: [(u8, f32); 8] = [
            (2, 62.),
            (7, 72.),
            (8, 82.),
            (1, 102.),
            (3, 102.),
            (4, 82.),
            (6, 72.),
            (5, 62.),
        ];
        let across = row.iter().map(|(_, size)| size).sum::<f32>() + 8. * (row.len() - 1) as f32;
        let floor = black().opacity(if theme.mode.is_dark() { 0.55 } else { 0.16 });
        let lineup = h_flex()
            .id("bots-lineup")
            .test_support()
            .w_full()
            .max_w(px(across))
            .items_end()
            .justify_between()
            .pb(px(14.))
            .children(row.into_iter().enumerate().map(|(i, (n, size))| {
                let excited = self.pal_hover == Some(n);
                let dance = Dance::of(i, excited);
                // The shadow first, so the figure stands on it; it shrinks as the figure leaves
                // the floor.
                let shadow = div()
                    .absolute()
                    .bottom(relative(0.03))
                    .h(px(4.))
                    .rounded_full()
                    .shadow(vec![BoxShadow {
                        color: floor,
                        offset: point(px(0.), px(1.)),
                        blur_radius: px(7.),
                        spread_radius: px(1.),
                        inset: false,
                    }]);
                let shadow_at = move |el: Div, pose: Pose| {
                    let w = 0.58 * (1. - 0.45 * pose.air);
                    el.left(relative((1. - w) / 2.))
                        .w(relative(w))
                        .opacity(1. - 0.5 * pose.air)
                };
                // The figure stands on its feet: squashing and stretching keep its bottom edge
                // on the floor and its middle where it was.
                let figure = div().absolute().child(portrait::in_box(n, size));
                let figure_at = move |el: Div, pose: Pose| {
                    el.left(relative((1. - pose.sx) / 2.))
                        .bottom(relative(pose.lift))
                        .w(relative(pose.sx))
                        .h(relative(pose.sy))
                };
                let key = |part: &str| {
                    SharedString::from(format!(
                        "pal-{n}-{part}-{}",
                        if excited { "hop" } else { "idle" }
                    ))
                };
                let (shadow, figure) = if crate::motion::enabled(cx) {
                    let period = dance.period;
                    (
                        shadow
                            .with_animation(
                                key("shadow"),
                                crate::motion::looping(period),
                                move |el, t| shadow_at(el, dance.pose(t)),
                            )
                            .into_any_element(),
                        figure
                            .with_animation(
                                key("figure"),
                                crate::motion::looping(period),
                                move |el, t| figure_at(el, dance.pose(t)),
                            )
                            .into_any_element(),
                    )
                } else {
                    (
                        shadow_at(shadow, Pose::REST).into_any_element(),
                        figure_at(figure, Pose::REST).into_any_element(),
                    )
                };
                div()
                    .id(SharedString::from(format!("pal-{n}")))
                    .test_support()
                    .relative()
                    .flex_none()
                    .w(relative(size / across))
                    .aspect_square()
                    .child(shadow)
                    .child(figure)
                    .on_hover(cx.listener(move |this, on: &bool, _, cx| {
                        // Leaving one clears only its own excitement: the pointer may already
                        // be over its neighbour.
                        let now = on.then_some(n);
                        if (*on || this.pal_hover == Some(n)) && this.pal_hover != now {
                            this.pal_hover = now;
                            cx.notify();
                        }
                    }))
            }));
        v_flex()
            .id("bots-empty")
            .test_support()
            .flex_1()
            .min_w_0()
            .items_center()
            .justify_center()
            .gap(px(12.))
            .px(px(40.))
            .child(lineup)
            .child(
                div()
                    .text_size(px(text::DISPLAY))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_center()
                    .child(t!("bot-empty-title")),
            )
            .child(
                div()
                    .max_w(px(460.))
                    .text_center()
                    .text_size(px(text::BODY))
                    .text_color(theme.muted_foreground)
                    .child(t!("bot-empty-note")),
            )
            .child(
                h_flex()
                    .pt(px(6.))
                    .gap(px(8.))
                    .child(
                        // Ink, not ember: ember is only "needs you" and Send (docs/COLOUR.md).
                        Button::new("bots-empty-add")
                            .outline()
                            .label(t!("bot-new"))
                            .on_click(
                                cx.listener(|this, _, window, cx| this.start_hiring(window, cx)),
                            ),
                    )
                    .child(
                        Button::new("bots-empty-connect")
                            .ghost()
                            .label(t!("bot-connect"))
                            .on_click(
                                cx.listener(|this, _, window, cx| {
                                    this.start_connecting(window, cx)
                                }),
                            ),
                    ),
            )
            .into_any_element()
    }
}

impl Render for BotsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("bots")
            .test_support()
            .key_context("Bots")
            .track_focus(&self.focus)
            .size_full()
            .child(self.fitted(cx))
    }
}

impl BotsView {
    /// The list of bots, the page picked and its settings, or those there's room for.
    fn shown(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.workspace.update(cx, |ws, cx| ws.bots_ensure(cx));
        self.muse_undrawn();
        // A bot picked from elsewhere (an alert, the palette) leaves what the last one had open,
        // as a pick from the list does.
        let picks = self.workspace.read(cx).bots.picks;
        if picks != self.picks {
            self.picks = picks;
            self.leave_for_another_bot();
        }
        let bot = self.selected(cx);
        let empty = self.workspace.read(cx).bots.bots.is_empty();
        let shown_group = self.shown_group(cx);
        let shown_staff = self.shown_staff(cx);
        let narrow = self.narrow();
        self.fold.list &= narrow;
        // Where only one fits, the list when it was asked for or there's no page to show.
        let list_alone = narrow
            && !empty
            && !self.board
            && (self.fold.list
                || (bot.is_none()
                    && self.hiring.is_none()
                    && self.adding.is_none()
                    && self.grouping.is_none()
                    && shown_group.is_none()
                    && !shown_staff));
        if let Some(b) = &bot
            && !list_alone
            && self.adding.is_none()
            && self.hiring.is_none()
            && self.grouping.is_none()
            && shown_group.is_none()
            && !shown_staff
        {
            self.fill(b, window, cx);
            if self.named_for.as_deref() != Some(&b.id) {
                self.named_for = Some(b.id.clone());
                let name = ask_words(b);
                self.fields
                    .message
                    .update(cx, |s, cx| s.set_placeholder(name, window, cx));
            }
            // A message that didn't go comes back, to send again.
            if self.fields.message.read(cx).value().is_empty()
                && let Some(text) = self
                    .workspace
                    .update(cx, |ws, _| ws.bots.unsent.remove(&b.id))
            {
                self.fields
                    .message
                    .update(cx, |s, cx| s.set_value(text, window, cx));
            }
            // Looking at a chat is seeing it.
            if !self.board {
                let id = b.id.clone();
                match b.platform {
                    Platform::Trek => self
                        .workspace
                        .update(cx, |ws, cx| ws.bot_seen_threads(&id, cx)),
                    _ => {
                        if let Some(c) = self.conversation_of(b, cx) {
                            self.workspace.update(cx, |ws, cx| ws.bot_seen(&id, &c, cx));
                        }
                    }
                }
            }
        }
        if let Some(g) = &shown_group
            && self.named_for.as_deref() != Some(&format!("group:{}", g.id))
        {
            self.named_for = Some(format!("group:{}", g.id));
            self.fields.message.update(cx, |s, cx| {
                s.set_placeholder(t!("bot-group-placeholder"), window, cx)
            });
        }
        if shown_staff && self.named_for.as_deref() != Some("staff") {
            self.named_for = Some("staff".into());
            let words = self.staff_placeholder(cx);
            self.fields
                .message
                .update(cx, |s, cx| s.set_placeholder(words, window, cx));
        }
        let main = if list_alone {
            self.list(true, cx)
        } else if self.hiring.is_some() {
            self.hire_view(cx)
        } else if self.adding.is_some() {
            self.connect_view(cx)
        } else if self.grouping.is_some() {
            self.group_form(cx)
        } else if self.board && !empty {
            self.board(window, cx)
        } else if let Some(g) = &shown_group {
            let gid = g.id.clone();
            self.workspace.update(cx, |ws, cx| ws.group_seen(&gid, cx));
            self.group_view(g, window, cx)
        } else if shown_staff {
            self.staff_view(cx)
        } else if let Some(b) = &bot {
            let header = self.header(b, cx);
            let chat = match b.platform {
                Platform::Muse => self.muse_page(b, window, cx),
                _ => self.chat(b, cx),
            };
            v_flex()
                .flex_1()
                .min_w_0()
                .h_full()
                .child(header)
                .child(chat)
                .into_any_element()
        } else {
            self.empty(cx)
        };
        let sheet = match &bot {
            Some(b)
                if (self.settings || self.desk.open && Self::has_desk(b))
                    && !list_alone
                    && !self.board
                    && self.adding.is_none()
                    && self.hiring.is_none()
                    && self.grouping.is_none()
                    && shown_group.is_none()
                    && !shown_staff =>
            {
                Some(match self.settings {
                    true => self.settings_sheet(b, cx),
                    false => self.desk_sheet(b, window, cx),
                })
            }
            _ => None,
        };
        self.sync_muse(cx);
        // Columns take the whole width, as several chats need it.
        let list = (!(self.board && !empty)
            && !narrow
            && (!empty
                || self.hiring.is_some()
                || self.adding.is_some()
                || self.grouping.is_some()))
        .then(|| self.list(false, cx));
        h_flex()
            .relative()
            .size_full()
            .children(list)
            .child(main)
            .children(sheet)
            .into_any_element()
    }
}

// ---------- pieces ----------

/// One task of a Trek bot's: what was asked, the steps taken, what it said, how it ended.
#[derive(Debug, Default, Clone, PartialEq)]
struct Task {
    ask: String,
    at: Option<i64>,
    steps: Vec<(String, ToolStatus)>,
    answer: String,
    took: Option<u32>,
    error: Option<String>,
}

/// A thread's transcript as tasks: each message the user sent starts one.
fn turns(items: &[Item]) -> Vec<Task> {
    let mut out: Vec<Task> = vec![];
    for item in items {
        match item {
            Item::User {
                text,
                at,
                aside: false,
                ..
            } => out.push(Task {
                ask: TrekBot::asked(text).trim().to_string(),
                at: *at,
                ..Default::default()
            }),
            _ if out.is_empty() => {}
            Item::Tool { title, status, .. } => {
                if let Some(t) = out.last_mut() {
                    t.steps.push((title.clone(), *status));
                }
            }
            Item::Assistant { text } if !text.trim().is_empty() => {
                // What it said last in the task is its answer; what it said between steps isn't.
                if let Some(t) = out.last_mut() {
                    t.answer = text.trim().to_string();
                }
            }
            Item::TurnEnd { at, took_secs } => {
                if let Some(t) = out.last_mut() {
                    t.took = Some(*took_secs);
                    t.at = t.at.or(Some(*at));
                }
            }
            Item::Error { text } => {
                if let Some(t) = out.last_mut() {
                    t.error = Some(text.shown().into_owned());
                }
            }
            _ => {}
        }
    }
    out
}

/// A thread's title as the task's name: without the bot's name it starts with.
fn task_title(bot: &str, title: &str) -> String {
    title
        .strip_prefix(bot)
        .and_then(|t| t.strip_prefix(": "))
        .unwrap_or(title)
        .to_string()
}

/// The model a thread runs on, by name.
fn thread_model(ws: &Workspace, thread: &str) -> Option<String> {
    let t = ws.thread(thread)?;
    let models = ws.models_for(&t.agent);
    Some(
        t.model
            .as_deref()
            .map(|m| crate::composer::model_name(&models, m))
            .or_else(|| crate::composer::default_model(&models).map(|m| m.name.clone()))
            .unwrap_or_else(|| t.agent.display_name()),
    )
}

/// The second line of a bot's row: what it's doing, or its newest line.
fn row_line(bot: &Bot, status: Status, last: Option<&str>, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let said = last.map(|l| one_line(&plain(l), 80)).unwrap_or_default();
    let (words, color) = match status {
        // Trek's trail word, as a working thread's row has it, in the working colour.
        Status::Working => {
            let secs = (trek_core::store::now_ms() / 1000).max(0) as u64;
            let word = crate::mascot::word(&bot.id, secs);
            (
                match said.is_empty() || bot.trek.is_none() {
                    true => format!("{word}…"),
                    false => format!("{word} · {}", one_line(&said, 50)),
                },
                crate::palette::working(cx),
            )
        }
        Status::NeedsYou => (
            if said.is_empty() {
                t!("mark-needs-you")
            } else {
                said
            },
            crate::palette::needs_you_text(cx),
        ),
        Status::Paused => (t!("sidebar-paused"), theme.muted_foreground),
        Status::Scheduled if said.is_empty() => (
            bot.trek
                .as_ref()
                .and_then(|t| t.schedule)
                .map(|s| t!("bot-runs", when = schedule_words(s)))
                .unwrap_or_else(|| t!("bot-scheduled")),
            theme.muted_foreground,
        ),
        _ if bot.platform == Platform::Muse && said.is_empty() => {
            (t!("bot-muse-role"), theme.muted_foreground)
        }
        _ if said.is_empty() => (t!("bot-staff-nothing-yet"), theme.muted_foreground),
        _ => (said, theme.muted_foreground),
    };
    div()
        .truncate()
        .text_size(px(text::LABEL))
        .text_color(color)
        .child(words)
        .into_any_element()
}

pub(crate) use muse_settings::{from_muse, words as muse_words};

/// A bot's picture at `size`, for elsewhere in Trek (a bot's tabs in the Browser).
pub(crate) fn bot_avatar(bot: &Bot, size: f32) -> AnyElement {
    avatar(bot, size)
}

/// A bot's picture at `size`.
pub(crate) fn avatar(bot: &Bot, size: f32) -> AnyElement {
    avatar_of(&bot.avatar(), size)
}

fn avatar_of(a: &Avatar, size: f32) -> AnyElement {
    match a {
        Avatar::Pal(n) => portrait::still(*n, size),
        Avatar::Image(path) => img(path.clone())
            .size(px(size))
            .flex_none()
            .rounded_full()
            .object_fit(ObjectFit::Cover)
            .into_any_element(),
    }
}

/// Where a character in the empty page's lineup is in its little dance: how high it is off the
/// floor (a share of its size), how squashed or stretched (its width and height as shares), and
/// how far through a hop it is (1 at the top, for its shadow).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pose {
    lift: f32,
    sx: f32,
    sy: f32,
    air: f32,
}

impl Pose {
    const REST: Pose = Pose {
        lift: 0.,
        sx: 1.,
        sy: 1.,
        air: 0.,
    };
}

/// One character's loop: its length, and the hops in it (where each starts in the loop, how
/// much of it it takes, and how high it goes as a share of the character's size). Between hops
/// it breathes. Each character's loop differs, so they never hop all at once; the one under the
/// pointer bounces quick and high instead.
#[derive(Clone, Copy, Debug)]
struct Dance {
    period: std::time::Duration,
    hops: [(f32, f32, f32); 2],
    breaths: f32,
}

impl Dance {
    fn of(i: usize, excited: bool) -> Self {
        use std::time::Duration;
        if excited {
            return Dance {
                period: Duration::from_millis(1100),
                hops: [(0., 0.5, 0.32), (0.5, 0.5, 0.22)],
                breaths: 0.,
            };
        }
        // Lengths that share no small beat, so the row keeps finding new moments.
        const LOOPS: [(u64, (f32, f32, f32), (f32, f32, f32)); 8] = [
            (3700, (0.10, 0.16, 0.20), (0.27, 0.16, 0.12)),
            (4300, (0.55, 0.15, 0.18), (0., 0., 0.)),
            (3100, (0.30, 0.18, 0.22), (0., 0., 0.)),
            (5300, (0.05, 0.12, 0.26), (0.62, 0.12, 0.18)),
            (3900, (0.70, 0.17, 0.20), (0., 0., 0.)),
            (4700, (0.38, 0.14, 0.16), (0.53, 0.14, 0.10)),
            (3400, (0.18, 0.20, 0.24), (0., 0., 0.)),
            (4100, (0.80, 0.15, 0.20), (0., 0., 0.)),
        ];
        let (ms, a, b) = LOOPS[i % LOOPS.len()];
        Dance {
            period: Duration::from_millis(ms),
            hops: [a, b],
            breaths: 2.,
        }
    }

    /// Where it is `t` of the way through its loop. At 0 and 1 it stands at rest, so the loop
    /// joins up and a held-still loop (Reduce motion) shows it standing.
    fn pose(&self, t: f32) -> Pose {
        use std::f32::consts::PI;
        for (start, len, height) in self.hops {
            if len > 0. && (start..start + len).contains(&t) {
                return hop((t - start) / len, height);
            }
        }
        // Breathing: a slow, slight swell, taller as it breathes in.
        let b = (2. * PI * self.breaths * t).sin().powi(2) * 0.025;
        Pose {
            lift: 0.,
            sx: 1. - b * 0.5,
            sy: 1. + b,
            air: 0.,
        }
    }
}

/// One hop, `u` of the way through it: a crouch, a leap that stretches it, and a landing that
/// squashes it and wobbles out. It starts and ends at rest.
fn hop(u: f32, height: f32) -> Pose {
    use std::f32::consts::PI;
    const CROUCH: f32 = 0.18;
    const AIR: f32 = 0.5;
    let squash = |k: f32| Pose {
        lift: 0.,
        sx: 1. + 0.7 * k,
        sy: 1. - k,
        air: 0.,
    };
    if u < CROUCH {
        // Down into a squash, then springing out of it into the leap's stretch.
        let c = u / CROUCH;
        if c < 0.6 {
            return squash(0.14 * (PI * 0.5 * c / 0.6).sin());
        }
        let e = (c - 0.6) / 0.4;
        let down = squash(0.14);
        return Pose {
            lift: 0.,
            sx: down.sx + (0.94 - down.sx) * e,
            sy: down.sy + (1.10 - down.sy) * e,
            air: 0.,
        };
    }
    if u < CROUCH + AIR {
        let a = (u - CROUCH) / AIR;
        let up = 4. * a * (1. - a);
        // Stretched as it leaves the floor and as it comes down, round at the top.
        let s = 0.10 * (1. - up);
        return Pose {
            lift: height * up,
            sx: 1. - 0.6 * s,
            sy: 1. + s,
            air: up,
        };
    }
    // The landing squashes it, and it wobbles out to standing.
    let b = (u - CROUCH - AIR) / (1. - CROUCH - AIR);
    squash(0.16 * (1. - b) * (-2. * b).exp() * (3. * PI * b).cos())
}

fn pal_image(n: u8, size: f32) -> AnyElement {
    portrait::still(n, size)
}

/// A count of what's new: ember when it needs the user, the ink otherwise.
fn count_badge(n: usize, needs_you: bool, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let (bg, fg) = if needs_you {
        (crate::palette::needs_you(cx), crate::palette::on_ember(cx))
    } else {
        (theme.foreground.opacity(0.82), theme.background)
    };
    div()
        .id("bot-count")
        .test_support()
        .flex_none()
        .min_w(px(18.))
        .h(px(18.))
        .px(px(5.))
        .rounded_full()
        .bg(bg)
        .flex()
        .items_center()
        .justify_center()
        .text_size(to_rems(text::META))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(fg)
        .child(if n > 99 {
            "99+".to_string()
        } else {
            n.to_string()
        })
        .into_any_element()
}

/// A bot's state as a small chip: the word with its mark (a turning loader while it works, the
/// ember dot when it needs you, emerald when it's done).
fn state_chip(bot: &Bot, status: Status, mood: Mood, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let mark: AnyElement = match status {
        Status::Working => Spinner::new()
            .xsmall()
            .color(crate::palette::working(cx))
            .into_any_element(),
        Status::NeedsYou => dot(crate::palette::needs_you(cx)),
        Status::Done if mood == Mood::Sad => dot(theme.muted_foreground),
        Status::Done => dot(crate::palette::emerald(cx)),
        Status::Scheduled => Icon::new(crate::assets::Lucide::Clock)
            .size(px(11.))
            .text_color(theme.muted_foreground)
            .into_any_element(),
        Status::Paused => Icon::new(crate::assets::Lucide::Pause)
            .size(px(11.))
            .text_color(theme.muted_foreground)
            .into_any_element(),
        Status::Idle => div().into_any_element(),
    };
    h_flex()
        .id(SharedString::from(format!(
            "bot-state-{}",
            status.label().to_lowercase().replace(' ', "-")
        )))
        .test_support()
        .flex_none()
        .gap(px(5.))
        .px(px(8.))
        .py(px(2.))
        .rounded_full()
        .bg(theme.foreground.opacity(0.06))
        .child(mark)
        .child(
            div()
                .text_size(to_rems(text::META))
                .font_weight(FontWeight::MEDIUM)
                .text_color(match status {
                    Status::NeedsYou => crate::palette::needs_you_text(cx),
                    Status::Working => crate::palette::working(cx),
                    _ => theme.foreground.opacity(0.75),
                })
                .child(match (status, bot.trek.as_ref().and_then(|t| t.schedule)) {
                    // A bot on a timer says when: "weekdays 08:30".
                    (Status::Scheduled, Some(when)) => schedule_words(when),
                    _ if mood == Mood::Sad => t!("mark-failed"),
                    _ if mood == Mood::Thinking => t!("doing-thinking"),
                    _ => status_name(status),
                }),
        )
        .into_any_element()
}

/// The user's message: on the right, in the ink.
fn mine(text_: &str, compact: bool, cx: &App) -> AnyElement {
    let theme = cx.theme();
    h_flex()
        .w_full()
        .justify_end()
        .pl(px(if compact { 24. } else { 80. }))
        .child(
            div()
                .min_w_0()
                .px(px(if compact { 10. } else { 14. }))
                .py(px(if compact { 6. } else { 8. }))
                .rounded(px(radius::CARD))
                .bg(theme.foreground.opacity(0.88))
                .text_color(theme.background)
                .text_size(px(if compact { text::LABEL } else { text::BODY }))
                .line_height(relative(1.45))
                .child(SharedString::from(text_.to_string())),
        )
        .into_any_element()
}

/// What the bot said: a card with its name (and the model it ran on), as plain text.
fn reply(
    bot: &Bot,
    model: Option<&str>,
    text_: &str,
    md: Option<Entity<TextViewState>>,
    compact: bool,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    v_flex()
        .w_full()
        .pr(px(if compact { 0. } else { 60. }))
        .child(
            v_flex()
                .gap(px(5.))
                .px(px(if compact { 10. } else { 14. }))
                .py(px(if compact { 8. } else { 10. }))
                .rounded(px(radius::CARD))
                .bg(portrait::tint(bot, theme.foreground).opacity(0.11))
                .when(!compact, |el| {
                    el.child(
                        h_flex()
                            .gap(px(6.))
                            .child(avatar(bot, 26.))
                            .child(
                                div()
                                    .text_size(px(text::LABEL))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(bot.name.clone()),
                            )
                            .when_some(model, |el, m| {
                                el.child(
                                    div()
                                        .px(px(6.))
                                        .rounded(px(radius::TAG))
                                        .bg(theme.foreground.opacity(0.06))
                                        .text_size(to_rems(text::META))
                                        .text_color(theme.muted_foreground)
                                        .child(m.to_string()),
                                )
                            }),
                    )
                })
                .child(match md {
                    // A Trek bot's answer is a Trek agent's, drawn as any thread's answer is.
                    Some(md) => div()
                        .min_w_0()
                        .child(crate::md::view(
                            &md,
                            None,
                            None,
                            px(if compact { text::LABEL } else { text::BODY }),
                            cx,
                        ))
                        .into_any_element(),
                    // Another platform's: text, never markup, so its words can't become links,
                    // cards or instructions.
                    None => div()
                        .text_size(px(if compact { text::LABEL } else { text::BODY }))
                        .line_height(relative(1.5))
                        .child(SharedString::from(text_.to_string()))
                        .into_any_element(),
                }),
        )
        .into_any_element()
}

/// Someone else in a bot's chat (a person writing to a Telegram bot).
fn person(name: &str, text_: &str, compact: bool, cx: &App) -> AnyElement {
    let theme = cx.theme();
    v_flex()
        .w_full()
        .pr(px(if compact { 0. } else { 60. }))
        .child(
            v_flex()
                .gap(px(4.))
                .px(px(if compact { 10. } else { 14. }))
                .py(px(if compact { 8. } else { 10. }))
                .rounded(px(radius::CARD))
                .border_1()
                .border_color(theme.foreground.opacity(0.09))
                .child(
                    div()
                        .text_size(px(text::LABEL))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(name.to_string()),
                )
                .child(
                    div()
                        .text_size(px(if compact { text::LABEL } else { text::BODY }))
                        .line_height(relative(1.5))
                        .child(SharedString::from(text_.to_string())),
                ),
        )
        .into_any_element()
}

/// The steps a task took, ticked off as they're done.
fn steps(steps: &[(String, ToolStatus)], compact: bool, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let hidden = steps.len().saturating_sub(STEPS_SHOWN);
    v_flex()
        .pl(px(if compact { 2. } else { 6. }))
        .gap(px(3.))
        .when(hidden > 0, |el| {
            el.child(
                div()
                    .text_size(to_rems(text::META))
                    .text_color(theme.muted_foreground)
                    .child(t!("bot-steps-before", count = hidden)),
            )
        })
        .children(steps.iter().skip(hidden).map(|(title, status)| {
            let mark: AnyElement = match status {
                ToolStatus::Done => Icon::new(crate::assets::Lucide::Check)
                    .size(px(10.))
                    .text_color(crate::palette::emerald(cx))
                    .into_any_element(),
                ToolStatus::Running => Spinner::new()
                    .xsmall()
                    .color(crate::palette::working(cx))
                    .into_any_element(),
                ToolStatus::Failed => Icon::new(crate::assets::Lucide::X)
                    .size(px(10.))
                    .text_color(crate::palette::failed(cx))
                    .into_any_element(),
                ToolStatus::Denied | ToolStatus::Interrupted => {
                    Icon::new(crate::assets::Lucide::CircleSlash)
                        .size(px(10.))
                        .text_color(theme.muted_foreground)
                        .into_any_element()
                }
            };
            h_flex()
                .gap(px(7.))
                .child(
                    div()
                        .size(px(15.))
                        .flex_none()
                        .rounded_full()
                        .bg(theme.foreground.opacity(0.05))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(mark),
                )
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_size(to_rems(text::META))
                        .text_color(theme.foreground.opacity(0.7))
                        .child(one_line(&title_label(title).shown(), 90)),
                )
        }))
        .into_any_element()
}

fn working_line(bot: &Bot, steps: &[(String, ToolStatus)], cx: &App) -> AnyElement {
    let theme = cx.theme();
    let now = steps
        .iter()
        .rev()
        .find(|(_, s)| *s == ToolStatus::Running)
        .map(|(t, _)| one_line(&title_label(t).shown(), 60));
    h_flex()
        .id("bot-working")
        .test_support()
        .gap(px(8.))
        .pl(px(6.))
        .child(portrait(
            &bot.avatar(),
            38.,
            if steps.is_empty() {
                Mood::Thinking
            } else {
                Mood::Working
            },
            0,
        ))
        .child(
            div()
                .text_size(px(text::LABEL))
                .text_color(theme.muted_foreground)
                .child(now.unwrap_or_else(|| {
                    if steps.is_empty() {
                        t!("bot-thinking")
                    } else {
                        t!("bot-working")
                    }
                })),
        )
        .into_any_element()
}

/// How a task ended, as a card: waiting on the user (with Review), done, or failed.
#[allow(clippy::too_many_arguments)]
fn result_card(
    bot: &Bot,
    thread: &str,
    title: &str,
    state: ThreadState,
    asks: Option<String>,
    task: &Task,
    compact: bool,
    cx: &mut Context<BotsView>,
) -> Option<AnyElement> {
    let theme = cx.theme().clone();
    let (icon, head, sub, main): (AnyElement, String, String, bool) = match state {
        ThreadState::NeedsApproval => (
            dot(crate::palette::needs_you(cx)),
            asks.unwrap_or_else(|| title.to_string()),
            t!("mark-needs-you"),
            true,
        ),
        ThreadState::Finished if task.took.is_some() => (
            Icon::new(crate::assets::Lucide::CircleCheck)
                .size(px(14.))
                .text_color(crate::palette::emerald(cx))
                .into_any_element(),
            title.to_string(),
            task.took
                .map(|s| t!("bot-finished-in", took = took_words(s)))
                .unwrap_or_else(|| t!("thread-finished")),
            false,
        ),
        ThreadState::Failed => (
            Icon::new(crate::assets::Lucide::CircleX)
                .size(px(14.))
                .text_color(crate::palette::failed(cx))
                .into_any_element(),
            t!("mark-failed"),
            task.error
                .as_deref()
                .map(|e| one_line(e, 90))
                .unwrap_or_else(|| title.to_string()),
            false,
        ),
        ThreadState::Paused => (
            Icon::new(crate::assets::Lucide::Pause)
                .size(px(13.))
                .text_color(theme.muted_foreground)
                .into_any_element(),
            title.to_string(),
            t!("thread-paused-at-limit"),
            false,
        ),
        _ => return None,
    };
    let open = thread.to_string();
    Some(
        h_flex()
            .id(SharedString::from(format!("bot-result-{thread}")))
            .test_support()
            .w_full()
            .when(!compact, |el| el.max_w(px(420.)))
            .gap(px(10.))
            .px(px(if compact { 8. } else { 12. }))
            .py(px(if compact { 7. } else { 9. }))
            .rounded(px(radius::CARD))
            .border_1()
            .border_color(theme.foreground.opacity(0.09))
            .bg(portrait::tint(bot, theme.foreground).opacity(0.08))
            .when(!compact, |el| {
                el.child(portrait(
                    &bot.avatar(),
                    44.,
                    match state {
                        ThreadState::Finished => Mood::Happy,
                        ThreadState::Failed => Mood::Sad,
                        ThreadState::NeedsApproval => Mood::Alert,
                        _ => Mood::Idle,
                    },
                    0,
                ))
            })
            .child(
                div()
                    .size(px(26.))
                    .flex_none()
                    .rounded_full()
                    .bg(theme.foreground.opacity(0.05))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .text_size(px(text::LABEL))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(head),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(to_rems(text::META))
                            .text_color(theme.muted_foreground)
                            .child(sub),
                    ),
            )
            .child(
                Button::new(SharedString::from(format!("bot-open-{open}")))
                    .xsmall()
                    // Review is for what needs you: ember, as Allow is.
                    .map(|b| match main {
                        true => crate::ui::ember_button(b, cx),
                        false => b.ghost(),
                    })
                    .label(if main {
                        t!("changes-review")
                    } else {
                        t!("settings-open")
                    })
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.open_thread(open.clone(), cx)),
                    ),
            )
            .into_any_element(),
    )
}

/// The composer's chip for another platform's bot: the platform and its model.
fn platform_chip(bot: &Bot, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let model = bot.config.model.clone().filter(|m| !m.is_empty());
    h_flex()
        .id("bot-platform")
        .test_support()
        .gap(px(6.))
        .px(px(8.))
        .py(px(3.))
        .rounded_full()
        .bg(theme.foreground.opacity(0.05))
        .text_size(px(text::LABEL))
        .text_color(theme.foreground.opacity(0.75))
        .child(bot.platform.label())
        .when_some(model, |el, m| {
            el.child(div().text_color(theme.muted_foreground).child(m))
        })
        .into_any_element()
}

/// What the composer's box says for `bot`.
fn ask_words(bot: &Bot) -> String {
    match bot.platform {
        Platform::GrokBot => t!("bot-ask-run", bot = &bot.name),
        Platform::Telegram => t!("bot-ask-as", bot = &bot.name),
        _ => t!("bot-ask-bot", bot = &bot.name),
    }
}

/// A quiet line under something of the user's, on the right.
fn aside_right(s: impl Into<SharedString>, cx: &App) -> AnyElement {
    div()
        .w_full()
        .text_right()
        .text_size(to_rems(text::META))
        .text_color(cx.theme().muted_foreground)
        .child(s.into())
        .into_any_element()
}

type Click = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// One line over the chat, with its action.
fn banner(
    id: &'static str,
    s: impl Into<SharedString>,
    action: Option<(String, Click)>,
    failed: bool,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    h_flex()
        .id(id)
        .test_support()
        .flex_none()
        .mx(px(20.))
        .mt(px(10.))
        .px(px(12.))
        .py(px(7.))
        .gap(px(10.))
        .rounded(px(radius::BUTTON))
        .bg(if failed {
            crate::palette::failed(cx).opacity(0.08)
        } else {
            theme.foreground.opacity(0.05)
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(text::LABEL))
                .child(s.into()),
        )
        .when_some(action, |el, (label, f)| {
            el.child(
                div().flex_none().child(
                    Button::new(SharedString::from(format!("{id}-action")))
                        .xsmall()
                        .outline()
                        .label(label)
                        .on_click(move |e, w, cx| f(e, w, cx)),
                ),
            )
        })
        .into_any_element()
}

fn local_day(ms: i64) -> Option<chrono::NaiveDate> {
    use chrono::TimeZone as _;
    chrono::Local
        .timestamp_millis_opt(ms)
        .single()
        .map(|t| t.date_naive())
}

fn day_divider(d: chrono::NaiveDate, cx: &App) -> AnyElement {
    use chrono::Datelike as _;
    let words = t!(
        "bot-long-date",
        weekday = t!("bot-weekday", weekday = d.weekday().number_from_monday()),
        day = d.day(),
        month = t!("bot-month", month = d.month())
    );
    div()
        .w_full()
        .pt(px(4.))
        .text_center()
        .text_size(to_rems(text::META))
        .text_color(cx.theme().muted_foreground)
        .child(words)
        .into_any_element()
}

/// When, for a row: the time today, the weekday this week, else the date.
fn clock(ms: i64) -> String {
    use chrono::{Datelike as _, TimeZone as _};
    let Some(t) = chrono::Local.timestamp_millis_opt(ms).single() else {
        return String::new();
    };
    let days = (chrono::Local::now().date_naive() - t.date_naive()).num_days();
    match days {
        0 => t.format("%H:%M").to_string(),
        1..=6 => t!("time-weekday", weekday = t.weekday().number_from_monday()),
        _ => t!(
            "bot-clock-day",
            day = t.day(),
            month = t!("time-month", month = t.month())
        ),
    }
}

fn took_words(secs: u32) -> String {
    match secs {
        0..=59 => format!("{secs}s"),
        60..=3599 => format!("{}m {}s", secs / 60, secs % 60),
        _ => format!("{}h {}m", secs / 3600, secs / 60 % 60),
    }
}

/// `status` as the page says it.
fn status_name(status: Status) -> String {
    match status {
        Status::Idle => t!("bot-status-idle"),
        Status::Working => t!("mark-working"),
        Status::NeedsYou => t!("mark-needs-you"),
        Status::Done => t!("thread-finished"),
        Status::Scheduled => t!("bot-status-timer"),
        Status::Paused => t!("sidebar-paused"),
    }
}

/// When `schedule` runs, as the page says it: the field takes `Schedule::text`'s words.
fn schedule_words(schedule: Schedule) -> String {
    let at = |hour: u32, minute: u32| format!("{hour:02}:{minute:02}");
    match schedule {
        Schedule::Day { hour, minute } => t!("bot-when-daily", time = at(hour, minute)),
        Schedule::Weekday { hour, minute } => t!("bot-when-weekdays", time = at(hour, minute)),
        Schedule::Week { day, hour, minute } => t!(
            "bot-when-weekly",
            weekday = day.min(6) + 1,
            time = at(hour, minute)
        ),
        Schedule::Hours { hours } => t!("bot-when-hours", hours = hours),
    }
}

fn parse_schedule(text: &str) -> Result<Option<Schedule>, Said> {
    if text.trim().is_empty() {
        Ok(None)
    } else {
        Schedule::parse(text).map(Some)
    }
}

fn platform_key(p: Platform) -> String {
    format!("{p:?}").to_lowercase()
}

fn short_list(items: &[String], n: usize) -> String {
    let some = items.iter().take(n).cloned().collect::<Vec<_>>().join(", ");
    match items.len().saturating_sub(n) {
        0 => some,
        more => t!("bot-list-more", items = some, count = more),
    }
}

/// A line of markdown as a preview reads it: without its marks (`#`, `*`, backticks).
fn plain(s: &str) -> String {
    s.chars()
        .filter(|c| !matches!(c, '#' | '*' | '`'))
        .collect()
}

fn one_line(s: &str, n: usize) -> String {
    let one = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() > n {
        format!("{}…", one.chars().take(n).collect::<String>())
    } else {
        one
    }
}

/// When a run comes, in words.
fn next_words(ms: i64) -> String {
    use chrono::{Datelike as _, TimeZone as _};
    match chrono::Local.timestamp_millis_opt(ms).single() {
        Some(t) if t.date_naive() == chrono::Local::now().date_naive() => {
            t!("bot-next-today", time = t.format("%H:%M").to_string())
        }
        Some(t) => t!(
            "bot-next-day",
            weekday = t!("time-weekday", weekday = t.weekday().number_from_monday()),
            day = t.day(),
            month = t!("time-month", month = t.month()),
            time = t.format("%H:%M").to_string()
        ),
        None => t!("bot-next-soon"),
    }
}

fn dot(color: Hsla) -> AnyElement {
    div()
        .size(px(7.))
        .flex_none()
        .rounded_full()
        .bg(color)
        .into_any_element()
}

fn caption(s: impl Into<SharedString>, cx: &App) -> AnyElement {
    div()
        .text_size(px(text::LABEL))
        .text_color(cx.theme().muted_foreground)
        .child(s.into())
        .into_any_element()
}

fn section(s: impl Into<SharedString>, cx: &App) -> AnyElement {
    div()
        .pt(px(8.))
        .text_size(px(text::LABEL))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(cx.theme().foreground.opacity(0.8))
        .child(s.into())
        .into_any_element()
}

fn field_row(label: impl Into<SharedString>, field: AnyElement, cx: &App) -> AnyElement {
    v_flex()
        .gap(px(5.))
        .child(
            div()
                .text_size(px(text::LABEL))
                .font_weight(FontWeight::MEDIUM)
                .text_color(cx.theme().muted_foreground)
                .child(label.into()),
        )
        .child(field)
        .into_any_element()
}

fn control_row(
    title: impl Into<SharedString>,
    detail: impl Into<SharedString>,
    control: AnyElement,
    cx: &App,
) -> AnyElement {
    h_flex()
        .gap(px(16.))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(px(text::BODY))
                        .font_weight(FontWeight::MEDIUM)
                        .child(title.into()),
                )
                .child(
                    div()
                        .text_size(px(text::LABEL))
                        .text_color(cx.theme().muted_foreground)
                        .child(detail.into()),
                ),
        )
        .child(control)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    // Not `super::*`: that brings GPUI's own `test` attribute in over the standard one.
    use super::{Task, one_line, parse_schedule, plain, short_list, task_title, took_words, turns};
    use trek_core::bots::TrekBot;
    use trek_core::store::{Item, ToolStatus};

    #[test]
    fn an_empty_schedule_is_none_and_a_bad_one_says_why() {
        assert_eq!(parse_schedule("  "), Ok(None));
        assert!(parse_schedule("daily 9:00").unwrap().is_some());
        assert!(parse_schedule("whenever").is_err());
    }

    #[test]
    fn long_lists_and_lines_are_cut_short() {
        let models: Vec<String> = (0..10).map(|i| format!("m{i}")).collect();
        assert_eq!(short_list(&models, 2), "m0, m1 and 8 more");
        assert_eq!(one_line("a\n b   c", 10), "a b c");
        assert_eq!(one_line("abcdef", 3), "abc…");
        assert_eq!(
            one_line(&plain("## How it **starts** in `main`"), 40),
            "How it starts in main"
        );
    }

    #[test]
    fn a_thread_reads_as_tasks_with_steps_and_the_last_thing_said() {
        let first = TrekBot::default().first_message("Quill", "Draft the post");
        let user = |text: &str| Item::User {
            text: text.into(),
            images: vec![],
            at: Some(1),
            resume: None,
            aside: false,
        };
        let items = vec![
            user(&first),
            Item::Assistant {
                text: "Looking.".into(),
            },
            Item::Tool {
                id: "1".into(),
                title: "Read notes.md".into(),
                detail: String::new(),
                output: String::new(),
                status: ToolStatus::Done,
            },
            Item::Assistant {
                text: "Drafted.".into(),
            },
            Item::TurnEnd {
                at: 5,
                took_secs: 74,
            },
            user("Shorter"),
            Item::Error {
                text: "It stopped.".into(),
            },
        ];
        let t = turns(&items);
        assert_eq!(t.len(), 2);
        assert_eq!(
            t[0],
            Task {
                ask: "Draft the post".into(),
                at: Some(1),
                steps: vec![("Read notes.md".into(), ToolStatus::Done)],
                answer: "Drafted.".into(),
                took: Some(74),
                error: None,
            }
        );
        assert_eq!(t[1].ask, "Shorter");
        assert_eq!(t[1].error.as_deref(), Some("It stopped."));
    }

    #[test]
    fn a_task_is_named_without_its_bot_and_timed_in_words() {
        assert_eq!(task_title("Quill", "Quill: Launch post"), "Launch post");
        assert_eq!(task_title("Quill", "Launch post"), "Launch post");
        assert_eq!(took_words(42), "42s");
        assert_eq!(took_words(74), "1m 14s");
        assert_eq!(took_words(3720), "1h 2m");
    }

    #[test]
    fn the_lineups_characters_hop_and_come_back_to_standing() {
        for excited in [false, true] {
            for i in 0..8 {
                let dance = super::Dance::of(i, excited);
                for t in [0., 1.] {
                    let p = dance.pose(t);
                    assert!(
                        (p.lift).abs() < 1e-3
                            && (p.sx - 1.).abs() < 0.01
                            && (p.sy - 1.).abs() < 0.01,
                        "{i} at {t}: {p:?}"
                    );
                }
                let high = (0..=1000)
                    .map(|k| dance.pose(k as f32 / 1000.).lift)
                    .fold(0f32, f32::max);
                assert!(high > 0.08, "{i} never leaves the floor");
                // Never squashed or stretched out of shape.
                for k in 0..=1000 {
                    let p = dance.pose(k as f32 / 1000.);
                    assert!(
                        (0.8..1.2).contains(&p.sx) && (0.8..1.2).contains(&p.sy),
                        "{i}: {p:?}"
                    );
                }
            }
        }
    }
}
