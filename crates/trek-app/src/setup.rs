//! Setup that waits for you. Trek's first screen goes straight to a thread with the best agent
//! that's signed in here; everything else is a checklist (Settings › Get Set Up, and a card
//! under the new-thread composer that can be put away), never a gate.
//!
//! - Where no agent is signed in yet, the new-thread screen offers the ways to start in plain
//!   words (`choices`): a Claude plan, a ChatGPT plan, or free (OpenRouter's free models, signed
//!   in to in the browser), each set up in place without a terminal (`Connect`,
//!   `connect_panel`), and API keys, local models and other agents under "Other ways".
//! - Each macOS permission is asked for when a feature first needs it, with a line on why
//!   (`Feature`, `ask_card`): computer use (Accessibility, Screen Recording), dictation
//!   (Microphone, Speech Recognition), banners for a thread that finished while you were away
//!   (Notifications), and an agent refused a protected folder (Full Disk Access). Local Network
//!   has no prompt Trek can raise or read: macOS shows its own, with Trek's reason
//!   (`NSLocalNetworkUsageDescription`), when a phone or another machine first connects.
//!   Nothing is asked at launch.

use crate::composer::look;
use crate::onboarding::Step;
use crate::permissions::{Grant, Permission, Status};
use crate::scale::text;
use crate::workspace::{Route, SettingsPage, SettingsPlace, SettingsSection, Workspace};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::path::Path;
use trek_core::AgentId;
use trek_core::catalog::DIRECT_PROVIDERS;
use trek_core::detect::{Availability, DetectedAgent};

/// A feature that needs macOS permissions, asked for when it's first used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Feature {
    ComputerUse,
    Dictation,
    /// A banner when a thread finishes while you're in another app.
    Banners,
    /// An agent was refused a protected folder (its name as shown: "~/Documents", "iCloud Drive").
    ProtectedFolder(String),
}

impl Feature {
    /// Its name in settings (`onboarding.asked`) and in the verify driver (`ask <key>`).
    pub fn key(&self) -> &'static str {
        match self {
            Feature::ComputerUse => "computer-use",
            Feature::Dictation => "dictation",
            Feature::Banners => "banners",
            Feature::ProtectedFolder(_) => "protected-folder",
        }
    }

    pub fn from_key(key: &str) -> Option<Feature> {
        Some(match key.trim() {
            "computer-use" => Feature::ComputerUse,
            "dictation" => Feature::Dictation,
            "banners" => Feature::Banners,
            "protected-folder" => Feature::ProtectedFolder("~/Documents".into()),
            _ => return None,
        })
    }

    /// The permissions it needs.
    pub fn needs(&self) -> &'static [Permission] {
        match self {
            Feature::ComputerUse => &[Permission::Accessibility, Permission::ScreenRecording],
            Feature::Dictation => &[Permission::Microphone, Permission::SpeechRecognition],
            Feature::Banners => &[Permission::Notifications],
            Feature::ProtectedFolder(_) => &[Permission::FullDiskAccess],
        }
    }

    /// The card's title.
    pub fn title(&self) -> String {
        match self {
            Feature::ComputerUse => "Computer use needs Accessibility and Screen Recording".into(),
            Feature::Dictation => "Dictation needs the Microphone and Speech Recognition".into(),
            Feature::Banners => "Banners need Notifications".into(),
            Feature::ProtectedFolder(folder) => format!("macOS kept the agent out of {folder}"),
        }
    }

    /// Why the feature needs them, in one line.
    pub fn why(&self) -> &'static str {
        match self {
            Feature::ComputerUse => {
                "So the agent can click and type in other apps, and see the windows it works in."
            }
            Feature::Dictation => "So Trek can hear you and turn what you say into text.",
            Feature::Banners => {
                "So Trek can tell you when a thread finishes while you're in another app."
            }
            Feature::ProtectedFolder(_) => {
                "Full Disk Access lets agents work in Documents, Desktop and iCloud Drive without a prompt for each folder."
            }
        }
    }

    fn icon(&self) -> Icon {
        match self {
            Feature::ComputerUse => Icon::new(crate::assets::Lucide::Monitor),
            Feature::Dictation => Icon::new(crate::assets::Lucide::Mic),
            Feature::Banners => Icon::new(IconName::Bell),
            Feature::ProtectedFolder(_) => Icon::new(crate::assets::Lucide::Lock),
        }
    }
}

/// Whether permission `p` at `status` still has to be granted for its feature: not granted and
/// something Trek can do about it (a bare `cargo run` can't ask at all; an unreadable Full Disk
/// Access counts as missing, since an agent was just refused).
pub fn still_needed(p: Permission, status: Status) -> bool {
    match status {
        Status::Granted | Status::NeedsApp => false,
        Status::Unknown => p == Permission::FullDiskAccess,
        Status::NotYet | Status::Denied | Status::Replaced => true,
    }
}

/// `feature`'s permissions that aren't granted, with where each stands (`status` reads one).
pub fn missing(
    feature: &Feature,
    status: impl Fn(Permission) -> Status,
) -> Vec<(Permission, Status)> {
    feature
        .needs()
        .iter()
        .map(|p| (*p, status(*p)))
        .filter(|(p, s)| still_needed(*p, *s))
        .collect()
}

/// The protected folder a tool's `output` says macOS refused, if it says one: "Operation not
/// permitted" on a path in Documents, Desktop, Downloads or iCloud Drive under `home`.
pub fn protected_refusal(output: &str, home: &Path) -> Option<String> {
    const FOLDERS: [(&str, &str); 4] = [
        ("Library/Mobile Documents", "iCloud Drive"),
        ("Documents", "~/Documents"),
        ("Desktop", "~/Desktop"),
        ("Downloads", "~/Downloads"),
    ];
    let home = home.to_string_lossy();
    output
        .lines()
        .filter(|l| l.contains("Operation not permitted"))
        .find_map(|line| {
            FOLDERS.iter().find_map(|(rel, name)| {
                let full = format!("{}/{rel}", home.trim_end_matches('/'));
                let tilde = format!("~/{rel}");
                let at = |p: &str| {
                    line.match_indices(p).any(|(i, _)| {
                        // The folder itself or something in it, not "Documents-old".
                        matches!(
                            line[i + p.len()..].chars().next(),
                            None | Some('/' | ':' | '\'' | '"' | ' ')
                        )
                    })
                };
                (at(&full) || at(&tilde)).then(|| name.to_string())
            })
        })
}

/// How good a ready agent is to start with: a vendor's own agent on your login first (Claude
/// Code, then Codex, then the rest), then a model on an API key, then a local model, the mock
/// last.
fn rank(agent: &AgentId) -> u8 {
    match agent {
        AgentId::ClaudeCode => 0,
        AgentId::Codex => 1,
        AgentId::Direct(p)
            if p == trek_core::catalog::MOCK_PROVIDER
                || p == trek_core::catalog::MOCK_RELAY_PROVIDER =>
        {
            6
        }
        AgentId::Direct(p) => {
            if DIRECT_PROVIDERS.iter().any(|d| d.id == p && d.local) {
                4
            } else {
                3
            }
        }
        _ => 2,
    }
}

/// The best agent of `ready` to start with (`rank`; the first of equals).
pub fn best_agent(ready: &[AgentId]) -> Option<AgentId> {
    ready.iter().min_by_key(|a| rank(a)).cloned()
}

/// The first web address in `line` (a sign-in page a CLI printed).
pub fn first_url(line: &str) -> Option<String> {
    let at = line.find("https://")?;
    let url: String = line[at..]
        .chars()
        .take_while(|c| !c.is_whitespace() && !matches!(c, '"' | '\'' | '<' | '>' | ')'))
        .collect();
    (url.len() > "https://".len()).then_some(url)
}

/// An agent being installed and signed in from the new-thread screen.
#[derive(Debug, Clone, PartialEq)]
pub struct Connect {
    pub agent: AgentId,
    pub stage: Stage,
    /// The last line the install or sign-in printed.
    pub line: String,
    /// The sign-in page, once the sign-in printed it.
    pub url: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Stage {
    Installing,
    /// Waiting for the user to finish in the browser.
    SigningIn,
    Failed(String),
}

/// One item of the setup checklist.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub step: Step,
    pub title: &'static str,
    pub detail: String,
    pub done: bool,
}

/// What the checklist needs to know, read from the workspace (kept apart for tests).
#[derive(Debug, Clone, Default)]
pub struct Facts {
    /// The best agent ready to use, by name.
    pub ready_agent: Option<String>,
    pub keys: bool,
    pub local_models: bool,
    pub phone: bool,
    /// The permissions every built-in feature needs are granted (macOS).
    pub permissions: bool,
    pub seen: Vec<String>,
}

impl Facts {
    pub fn of(ws: &Workspace) -> Facts {
        let ready = ws.ready_agents_found();
        let best = best_agent(&ready);
        let s = &ws.settings;
        Facts {
            ready_agent: best.map(|a| a.display_name()),
            keys: !s.api_providers.is_empty() || !ws.keyed_providers().is_empty(),
            local_models: ready.iter().any(|a| rank(a) == 4),
            phone: s.mobile.enabled || !ws.machines.list.is_empty(),
            permissions: permissions_granted(),
            seen: s.onboarding.seen.clone(),
        }
    }
}

/// Every permission a built-in feature needs is granted. Looked at no more than every two
/// seconds: the new-thread screen's card asks on every draw, and each look asks macOS (TCC, the
/// notification center) or opens a file (Full Disk Access).
fn permissions_granted() -> bool {
    use std::cell::Cell;
    use std::time::{Duration, Instant};
    thread_local! {
        static LAST: Cell<Option<(Instant, bool)>> = const { Cell::new(None) };
    }
    if let Some((at, granted)) = LAST.get()
        && at.elapsed() < Duration::from_secs(2)
        && !cfg!(any(test, feature = "test-support"))
    {
        return granted;
    }
    let granted = crate::permissions::Permission::ALL
        .iter()
        .filter(|p| !p.optional())
        .all(|p| !still_needed(*p, crate::permissions::status(*p)));
    LAST.set(Some((Instant::now(), granted)));
    granted
}

/// The setup checklist, in the order it's best done: Settings › Get Set Up and the card under
/// the new-thread composer. `mac`: the permissions item is there.
pub fn checklist(f: &Facts, mac: bool) -> Vec<Item> {
    let seen = |s: Step| f.seen.iter().any(|k| k == s.key());
    let mut items = vec![
        Item {
            step: Step::Agents,
            title: "Your agents",
            detail: match &f.ready_agent {
                Some(name) => format!("{name} is ready. Add others and their logins."),
                None => {
                    "Install an agent CLI and sign in, or use an API key or a local model.".into()
                }
            },
            done: f.ready_agent.is_some(),
        },
        Item {
            step: Step::Appearance,
            title: "Appearance",
            detail: "Theme, glass, motion and text size.".into(),
            done: seen(Step::Appearance),
        },
        Item {
            step: Step::Approvals,
            title: "Approvals",
            detail: "How much an agent may do before it asks you.".into(),
            done: seen(Step::Approvals),
        },
        Item {
            step: Step::Providers,
            title: "API keys",
            detail: "Models by the token, from OpenRouter, Anthropic, OpenAI and more.".into(),
            done: f.keys || seen(Step::Providers),
        },
        Item {
            step: Step::LocalModels,
            title: "Local models",
            detail: "Ollama, LM Studio, llama.cpp or MLX on this computer.".into(),
            done: f.local_models || seen(Step::LocalModels),
        },
        Item {
            step: Step::Phone,
            title: "Phone & machines",
            detail: "Follow and steer threads from your phone or another computer.".into(),
            done: f.phone || seen(Step::Phone),
        },
    ];
    if mac {
        items.push(Item {
            step: Step::Permissions,
            title: "Mac permissions",
            detail: "Optional: each is asked for when a feature first needs it.".into(),
            done: f.permissions || seen(Step::Permissions),
        });
    }
    items
}

/// The checklist on this computer.
pub fn checklist_here(ws: &Workspace) -> Vec<Item> {
    checklist(&Facts::of(ws), cfg!(target_os = "macos"))
}

/// A card's surface: the composer card's fill, hairline and shadow.
fn surface(cx: &App) -> Div {
    v_flex()
        .w_full()
        .rounded(px(crate::fluent::surface(crate::scale::radius::CARD)))
        .bg(look::card_fill(cx))
        .border_1()
        .border_color(look::ring(cx))
        .shadow(look::card_shadow(cx))
}

/// The leading mark of a card: an icon on a soft square.
fn mark(icon: Icon, cx: &App) -> AnyElement {
    div()
        .flex_none()
        .size(px(28.))
        .rounded(px(crate::fluent::control(crate::scale::radius::CONTROL)))
        .flex()
        .items_center()
        .justify_center()
        .bg(look::chip_fill(cx))
        .child(icon.size(px(15.)).text_color(cx.theme().muted_foreground))
        .into_any_element()
}

/// The card over the composer that asks for a feature's permissions, while any is missing.
pub fn ask_card(ws: &Entity<Workspace>, cx: &App) -> Option<AnyElement> {
    let w = ws.read(cx);
    let feature = w.permission_ask.clone()?;
    let missing = missing(&feature, crate::permissions::status);
    if missing.is_empty() {
        return None;
    }
    let theme = cx.theme().clone();
    let prompted = w.permission_prompted.clone();
    let buttons = missing.iter().map(|(p, status)| {
        let p = *p;
        let label = match (status, p.grant(*status, prompted.contains(&p))) {
            (Status::Replaced, _) => "Restart Trek".to_string(),
            (_, Grant::Prompt) => format!("Allow {}", short_name(p)),
            (_, Grant::Pane) => format!("Open {} settings", short_name(p)),
        };
        let ws = ws.clone();
        Button::new(SharedString::from(format!("ask-grant-{}", p.key())))
            .small()
            // An agent's work waits on it: ember, as the approval card's Allow is.
            .map(|b| match p == missing[0].0 {
                true => crate::ui::ember_button(b, cx),
                false => b.outline(),
            })
            .label(label)
            .on_click(move |_, _, cx| ws.update(cx, |ws, cx| ws.grant_for_ask(p, cx)))
            .into_any_element()
    });
    let dismiss = ws.clone();
    Some(
        h_flex()
            .w_full()
            .justify_center()
            .px_6()
            .pb(px(10.))
            .child(
                surface(cx)
                    .id("permission-ask")
                    .test_support()
                    .max_w(w.column())
                    .child(
                        h_flex()
                            .items_start()
                            .gap(px(12.))
                            .px(px(14.))
                            .py(px(12.))
                            .child(mark(feature.icon(), cx))
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap(px(3.))
                                    .child(
                                        div()
                                            .text_size(px(text::TITLE))
                                            .font_medium()
                                            .child(feature.title()),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(text::BODY))
                                            .line_height(relative(1.45))
                                            .text_color(theme.muted_foreground)
                                            .child(feature.why()),
                                    )
                                    .child(
                                        h_flex()
                                            .pt(px(8.))
                                            .gap(px(8.))
                                            .flex_wrap()
                                            .children(buttons),
                                    ),
                            )
                            .child(
                                crate::ui::icon_button("ask-dismiss", IconName::Close, "Not now")
                                    .on_click(move |_, _, cx| {
                                        dismiss.update(cx, |ws, cx| ws.dismiss_permission_ask(cx))
                                    }),
                            ),
                    ),
            )
            .into_any_element(),
    )
}

/// What a button calls a permission.
fn short_name(p: Permission) -> &'static str {
    match p {
        Permission::ScreenRecording => "Screen Recording",
        Permission::FullDiskAccess => "Full Disk Access",
        other => other.title(),
    }
}

/// The provider "Start free" signs in to: OpenRouter, whose free models cost nothing to use.
pub const FREE_PROVIDER: &str = "openrouter";

/// The agent "Start free" sets up: Trek's own agent on OpenRouter's free models.
pub fn free_agent() -> AgentId {
    AgentId::Direct(FREE_PROVIDER.into())
}

/// One way to start, on the new-thread screen when no agent is ready, in plain words: what the
/// person has, not what the software is called.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    /// Its row's id (and the verify driver's handle for it).
    pub id: &'static str,
    /// Its button's id.
    pub go: &'static str,
    pub agent: AgentId,
    pub title: &'static str,
    /// What it needs, in one line.
    pub needs: String,
    /// What's here already, if anything.
    pub mark: Option<&'static str>,
    /// Its button, when there's something to do.
    pub action: Option<&'static str>,
}

/// The ways to start, as `agents` (what the last look found) and `free_ready` (OpenRouter has a
/// key) have them: Claude's plan, ChatGPT's plan, or free. `off`: the agents turned off in
/// Settings, by key.
pub fn choices(agents: &[DetectedAgent], free_ready: bool, off: &[String]) -> Vec<Choice> {
    let found = |agent: &AgentId| {
        agents
            .iter()
            .find(|a| a.agent == *agent)
            .map_or(Availability::NotInstalled, |a| a.availability.clone())
    };
    let plan = |id, go, agent: AgentId, title, plan: &str, app: &str| {
        let (mark, action, needs) = match found(&agent) {
            Availability::Ready if off.contains(&agent.key()) => (
                Some("Turned off"),
                Some("Turn on"),
                format!("Uses your {plan} through {app}."),
            ),
            Availability::Ready => (
                Some("Signed in"),
                None,
                format!("Uses your {plan} through {app}."),
            ),
            Availability::NeedsLogin => (
                Some("Installed, not signed in"),
                Some("Sign in"),
                format!("Needs a {plan}. {app} is installed: sign in with your account."),
            ),
            _ => (
                None,
                Some("Set up"),
                format!("Needs a {plan}. Trek installs {app}, then you sign in."),
            ),
        };
        Choice {
            id,
            go,
            agent,
            title,
            needs,
            mark,
            action,
        }
    };
    vec![
        plan(
            "connect-claude",
            "connect-claude-go",
            AgentId::ClaudeCode,
            "I pay for Claude",
            "paid Claude plan",
            "Claude Code",
        ),
        plan(
            "connect-chatgpt",
            "connect-chatgpt-go",
            AgentId::Codex,
            "I pay for ChatGPT",
            "ChatGPT plan",
            "Codex",
        ),
        Choice {
            id: "connect-free",
            go: "connect-free-go",
            agent: free_agent(),
            title: "Start free",
            needs: "Needs a free OpenRouter account, made in your browser with no card. Free models are slower and have a daily limit.".into(),
            mark: free_ready.then_some("Ready"),
            action: (!free_ready).then_some("Start free"),
        },
    ]
}

/// The panel on the new-thread screen when no agent is ready to answer: the ways to start in
/// plain words (`choices`), each set up in place, without a terminal, then how it's going.
/// `None` once an agent is ready.
pub fn connect_panel(ws: &Entity<Workspace>, cx: &App) -> Option<AnyElement> {
    let w = ws.read(cx);
    let connect = w.connect.clone();
    if connect.is_none() && (w.detecting || !w.needs_an_agent()) {
        return None;
    }
    let Some(connect) = connect else {
        return Some(choices_card(ws, cx));
    };
    let theme = cx.theme().clone();
    let agent = connect.agent.clone();
    let free = agent == free_agent();
    let name = agent.display_name();
    let go = {
        let (ws, agent) = (ws.clone(), agent.clone());
        move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
            ws.update(cx, |ws, cx| ws.connect_agent(agent.clone(), cx))
        }
    };
    let (title, body, action): (String, String, AnyElement) = match &connect.stage {
        Stage::Installing => (
            format!("Installing {name}…"),
            connect.line.clone(),
            cancel_button(ws),
        ),
        Stage::SigningIn => (
            format!("Finish signing in to {name} in your browser"),
            // "Start free" says how it's going in Trek's words; a CLI's own lines (its prompt
            // for a pasted code) mean nothing here.
            if free && !connect.line.is_empty() {
                connect.line.clone()
            } else {
                "Trek picks it up as soon as you're signed in.".into()
            },
            h_flex()
                .gap(px(8.))
                .children(connect.url.clone().map(|url| {
                    Button::new("connect-open-page")
                        .small()
                        .outline()
                        .label("Open the sign-in page")
                        .on_click(move |_, _, cx| cx.open_url(&url))
                }))
                .child(cancel_button(ws))
                .into_any_element(),
        ),
        Stage::Failed(why) => (
            format!("{name} isn't ready yet"),
            why.clone(),
            h_flex()
                .gap(px(8.))
                .child(
                    Button::new("connect-retry")
                        .small()
                        .primary()
                        .label("Try again")
                        .on_click(go.clone()),
                )
                .child({
                    let ws = ws.clone();
                    let agent = agent.clone();
                    if free {
                        // A key pasted in Settings is the other way to OpenRouter.
                        Button::new("connect-keys")
                            .small()
                            .ghost()
                            .label("Use a key instead")
                            .on_click(move |_, _, cx| {
                                crate::privacy::count_setup_step("link:keys");
                                ws.update(cx, |ws, cx| {
                                    ws.cancel_connect(cx);
                                    ws.open_settings(SettingsSection::ApiKeys, cx)
                                })
                            })
                    } else {
                        Button::new("connect-terminal")
                            .small()
                            .ghost()
                            .label("Do it in a terminal")
                            .on_click(move |_, _, cx| {
                                ws.update(cx, |ws, cx| ws.connect_in_terminal(&agent, cx))
                            })
                    }
                })
                .into_any_element(),
        ),
    };
    let busy = matches!(connect.stage, Stage::Installing | Stage::SigningIn);
    let lead = if busy {
        Spinner::new().small().into_any_element()
    } else {
        Icon::new(IconName::TriangleAlert)
            .size(px(18.))
            .text_color(crate::palette::caution(cx))
            .into_any_element()
    };
    Some(
        surface(cx)
            .id("connect-agent")
            .test_support()
            .child(
                h_flex()
                    .items_start()
                    .gap(px(12.))
                    .px(px(16.))
                    .py(px(14.))
                    .child(
                        div()
                            .pt(px(2.))
                            .w(px(24.))
                            .flex()
                            .justify_center()
                            .child(lead),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(4.))
                            .child(div().text_size(px(text::TITLE)).font_medium().child(title))
                            .when(!body.is_empty(), |el| {
                                el.child(
                                    div()
                                        .text_size(px(text::BODY))
                                        .line_height(relative(1.45))
                                        .text_color(theme.muted_foreground)
                                        .when(busy, |el| el.truncate())
                                        .child(body),
                                )
                            })
                            .child(h_flex().pt(px(8.)).child(action)),
                    ),
            )
            .into_any_element(),
    )
}

/// The ways to start (`choices`), a row each with what it needs and what's here, and the other
/// ways one click further: an API key, a model on this computer, another agent.
fn choices_card(ws: &Entity<Workspace>, cx: &App) -> AnyElement {
    // Counted once a run, with a yes to usage totals: how many first sessions get this far. A
    // first session draws it behind the card asking, so it's counted once it can be.
    static SHOWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !SHOWN.load(std::sync::atomic::Ordering::Relaxed)
        && crate::privacy::count_setup_step("shown")
    {
        SHOWN.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    let w = ws.read(cx);
    let theme = cx.theme().clone();
    let muted = theme.muted_foreground;
    let free_ready = w.ready_agents_found().contains(&free_agent());
    let others_open = w.connect_others;
    let agents = w.agents_to_start_with();
    let rows = choices(&agents, free_ready, &w.settings.disabled_agents)
        .into_iter()
        .map(|c| {
            let lead = if c.agent == free_agent() {
                Icon::new(crate::assets::Lucide::Gift)
                    .size(px(18.))
                    .text_color(muted)
                    .into_any_element()
            } else {
                crate::ui::agent_logo(&c.agent, px(22.), cx)
            };
            let button = c.action.map(|label| {
                let (ws, agent) = (ws.clone(), c.agent.clone());
                Button::new(c.go)
                    .small()
                    .outline()
                    .label(label)
                    .on_click(move |_, _, cx| {
                        ws.update(cx, |ws, cx| ws.connect_agent(agent.clone(), cx))
                    })
            });
            h_flex()
                .id(c.id)
                .test_support()
                .items_center()
                .gap(px(12.))
                .px(px(16.))
                .py(px(12.))
                .border_t_1()
                .border_color(look::hairline(cx))
                .child(div().w(px(24.)).flex().justify_center().child(lead))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap(px(2.))
                        .child(
                            h_flex()
                                .gap(px(8.))
                                .items_baseline()
                                .child(
                                    div()
                                        .text_size(px(text::TITLE))
                                        .font_medium()
                                        .child(c.title),
                                )
                                .children(c.mark.map(|mark| {
                                    div()
                                        .text_size(px(text::LABEL))
                                        .text_color(muted)
                                        .child(mark)
                                })),
                        )
                        .child(
                            div()
                                .text_size(px(text::BODY))
                                .line_height(relative(1.45))
                                .text_color(muted)
                                .child(c.needs),
                        ),
                )
                .children(button)
        });
    let link = |id: &'static str, label: &'static str, place: SettingsPlace| {
        let ws = ws.clone();
        Button::new(id)
            .ghost()
            .xsmall()
            .label(label)
            .on_click(move |_, _, cx| {
                crate::privacy::count_setup_step(match id {
                    "connect-keys" => "link:keys",
                    "connect-local" => "link:local",
                    _ => "link:agent",
                });
                ws.update(cx, |ws, cx| ws.open_settings(place, cx))
            })
    };
    let toggle = {
        let ws = ws.clone();
        Button::new("connect-others")
            .ghost()
            .xsmall()
            .label("Other ways")
            .icon(
                Icon::new(if others_open {
                    IconName::ChevronDown
                } else {
                    IconName::ChevronRight
                })
                .xsmall(),
            )
            .on_click(move |_, _, cx| {
                ws.update(cx, |ws, cx| {
                    ws.connect_others = !ws.connect_others;
                    if ws.connect_others {
                        crate::privacy::count_setup_step("other-ways");
                    }
                    cx.notify();
                })
            })
    };
    surface(cx)
        .id("connect-agent")
        .test_support()
        .child(
            v_flex()
                .px(px(16.))
                .pt(px(14.))
                .pb(px(12.))
                .gap(px(4.))
                .child(
                    div()
                        .text_size(px(text::TITLE))
                        .font_medium()
                        .child("How do you want to start?"),
                )
                .child(
                    div()
                        .text_size(px(text::BODY))
                        .line_height(relative(1.45))
                        .text_color(muted)
                        .child("Trek works with the AI you already pay for. No plan? Start free."),
                ),
        )
        .children(rows)
        .child(
            h_flex()
                .flex_wrap()
                .px(px(12.))
                .py(px(6.))
                .gap(px(2.))
                .border_t_1()
                .border_color(look::hairline(cx))
                .text_size(px(text::BODY))
                .text_color(muted)
                .child(toggle)
                .when(others_open, |el| {
                    el.child(link(
                        "connect-keys",
                        "An API key",
                        SettingsSection::ApiKeys.into(),
                    ))
                    .child(link(
                        "connect-local",
                        "A model on this computer",
                        SettingsSection::LocalModels.into(),
                    ))
                    .child(link(
                        "connect-other",
                        "Another agent",
                        SettingsPage::Agents.into(),
                    ))
                }),
        )
        .into_any_element()
}

fn cancel_button(ws: &Entity<Workspace>) -> AnyElement {
    let ws = ws.clone();
    Button::new("connect-cancel")
        .small()
        .ghost()
        .label("Cancel")
        .on_click(move |_, _, cx| ws.update(cx, |ws, cx| ws.cancel_connect(cx)))
        .into_any_element()
}

/// The small card under the new-thread composer while setup has things left: how far it's got,
/// the checklist, and a way to put it and its page away for good.
pub fn setup_card(ws: &Entity<Workspace>, cx: &App) -> Option<AnyElement> {
    let w = ws.read(cx);
    if !w.setup_left() || w.connect.is_some() || w.needs_an_agent() {
        return None;
    }
    let items = checklist_here(w);
    let done = items.iter().filter(|i| i.done).count();
    let theme = cx.theme().clone();
    let next = items
        .iter()
        .find(|i| !i.done)
        .map(|i| i.title)
        .unwrap_or("");
    let (open, dismiss) = (ws.clone(), ws.clone());
    Some(
        // The composer card's own surface: background art can be behind it, in any colour.
        surface(cx)
            .id("setup-card")
            .test_support()
            .flex_row()
            .items_center()
            .gap(px(10.))
            .pl(px(12.))
            .pr(px(6.))
            .py(px(6.))
            .child(
                Icon::new(crate::icons::Mark::Setup)
                    .size(px(15.))
                    .text_color(theme.muted_foreground),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(text::BODY))
                    .text_color(theme.muted_foreground)
                    .child(format!(
                        "Set up the rest when you like · {done} of {} done · next: {next}",
                        items.len()
                    )),
            )
            .child(
                Button::new("setup-card-open")
                    .ghost()
                    .xsmall()
                    .label("Get set up")
                    .on_click(move |_, _, cx| {
                        open.update(cx, |ws, cx| {
                            ws.navigate(Route::Settings(SettingsPage::GetSetUp), cx)
                        })
                    }),
            )
            .child(
                crate::ui::icon_button("setup-card-dismiss", IconName::Close, "Finish setup")
                    .xsmall()
                    .on_click(move |_, _, cx| dismiss.update(cx, |ws, cx| ws.hide_setup(cx))),
            )
            .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    use super::{
        Facts, Feature, Stage, best_agent, checklist, choices, first_url, free_agent, missing,
        protected_refusal, still_needed,
    };
    use crate::onboarding::Step;
    use crate::permissions::{Permission, Status};
    use std::path::Path;
    use trek_core::AgentId;
    use trek_core::detect::{Availability, DetectedAgent};

    #[test]
    fn each_feature_asks_only_for_what_it_needs_and_says_why_in_a_line() {
        for f in [
            Feature::ComputerUse,
            Feature::Dictation,
            Feature::Banners,
            Feature::ProtectedFolder("~/Documents".into()),
        ] {
            assert!(!f.needs().is_empty());
            assert!(!f.why().contains('\n') && f.why().len() < 120, "{f:?}");
            assert_eq!(Feature::from_key(f.key()).map(|g| g.key()), Some(f.key()));
        }
        assert_eq!(
            Feature::ComputerUse.needs(),
            [Permission::Accessibility, Permission::ScreenRecording]
        );
        assert_eq!(
            Feature::Dictation.needs(),
            [Permission::Microphone, Permission::SpeechRecognition]
        );
        assert_eq!(Feature::Banners.needs(), [Permission::Notifications]);
        // Granted ones aren't asked for again; one that can't be asked in this build isn't either.
        let half = |p| match p {
            Permission::Accessibility => Status::Granted,
            _ => Status::NotYet,
        };
        assert_eq!(
            missing(&Feature::ComputerUse, half),
            [(Permission::ScreenRecording, Status::NotYet)]
        );
        assert!(missing(&Feature::Dictation, |_| Status::NeedsApp).is_empty());
        assert!(missing(&Feature::Dictation, |_| Status::Granted).is_empty());
        // Full Disk Access can't be read on every Mac: a refusal says it's missing.
        assert!(still_needed(Permission::FullDiskAccess, Status::Unknown));
        assert!(!still_needed(Permission::Notifications, Status::Unknown));
        assert!(still_needed(Permission::Microphone, Status::Denied));
    }

    #[test]
    fn a_refused_protected_folder_is_named() {
        let home = Path::new("/Users/ada");
        let ls = "ls: /Users/ada/Documents/taxes: Operation not permitted";
        assert_eq!(protected_refusal(ls, home).as_deref(), Some("~/Documents"));
        assert_eq!(
            protected_refusal("cat: ~/Desktop/a.txt: Operation not permitted", home).as_deref(),
            Some("~/Desktop")
        );
        let icloud = "open '/Users/ada/Library/Mobile Documents/com~apple~CloudDocs/x': Operation not permitted";
        assert_eq!(
            protected_refusal(icloud, home).as_deref(),
            Some("iCloud Drive")
        );
        // Not a refusal, another folder, or a folder that only starts the same.
        assert_eq!(
            protected_refusal("/Users/ada/Documents: No such file", home),
            None
        );
        assert_eq!(
            protected_refusal("/Users/ada/code: Operation not permitted", home),
            None
        );
        assert_eq!(
            protected_refusal("/Users/ada/Documents-old/x: Operation not permitted", home),
            None
        );
    }

    #[test]
    fn the_best_signed_in_agent_comes_first() {
        let mock = AgentId::Direct(trek_core::catalog::MOCK_PROVIDER.into());
        let ollama = AgentId::Direct("ollama".into());
        let openrouter = AgentId::Direct("openrouter".into());
        let cursor = AgentId::Acp("cursor".into());
        assert_eq!(
            best_agent(&[mock.clone(), ollama.clone(), openrouter.clone()]),
            Some(openrouter.clone())
        );
        assert_eq!(best_agent(&[ollama.clone(), mock.clone()]), Some(ollama));
        assert_eq!(
            best_agent(&[cursor.clone(), openrouter, AgentId::Codex]),
            Some(AgentId::Codex)
        );
        assert_eq!(
            best_agent(&[AgentId::Codex, AgentId::ClaudeCode]),
            Some(AgentId::ClaudeCode)
        );
        assert_eq!(best_agent(&[mock.clone()]), Some(mock));
        assert_eq!(best_agent(&[]), None);
    }

    /// With no agent ready, the ways to start are what the person has, in plain words: a
    /// Claude plan, a ChatGPT plan, or nothing yet. Each says what it needs and what's here.
    #[test]
    fn the_ways_to_start_say_what_they_need_and_what_is_here() {
        let found = |agent, availability| DetectedAgent {
            name: String::new(),
            agent,
            path: None,
            version: None,
            availability,
            models: vec![],
            install_hint: None,
        };
        let fresh = choices(&[], false, &[]);
        let titles: Vec<&str> = fresh.iter().map(|c| c.title).collect();
        assert_eq!(
            titles,
            ["I pay for Claude", "I pay for ChatGPT", "Start free"]
        );
        assert_eq!(
            fresh.iter().map(|c| c.agent.clone()).collect::<Vec<_>>(),
            [AgentId::ClaudeCode, AgentId::Codex, free_agent()]
        );
        assert_eq!(free_agent(), AgentId::Direct("openrouter".into()));
        for c in &fresh {
            assert_eq!(c.mark, None, "{c:?}");
            // One line each, with none of the words people don't know yet.
            assert!(!c.needs.contains('\n') && c.needs.len() < 140, "{c:?}");
            for jargon in ["API key", "CLI", "ACP", "local model"] {
                assert!(
                    !c.needs.contains(jargon) && !c.title.contains(jargon),
                    "{c:?}"
                );
            }
        }
        assert_eq!(fresh[0].action, Some("Set up"));
        assert!(fresh[0].needs.starts_with("Needs a paid Claude plan."));
        assert!(fresh[1].needs.starts_with("Needs a ChatGPT plan."));
        assert_eq!(fresh[2].action, Some("Start free"));
        // Claude Code installed but signed out, Codex signed in, a free key kept.
        let here = choices(
            &[
                found(AgentId::ClaudeCode, Availability::NeedsLogin),
                found(AgentId::Codex, Availability::Ready),
            ],
            true,
            &[],
        );
        assert_eq!(here[0].mark, Some("Installed, not signed in"));
        assert_eq!(here[0].action, Some("Sign in"));
        assert_eq!(here[1].mark, Some("Signed in"));
        assert_eq!(here[1].action, None);
        // Signed in but turned off in Settings: there's something to press.
        let off = choices(
            &[found(AgentId::Codex, Availability::Ready)],
            false,
            &[AgentId::Codex.key()],
        );
        assert_eq!(off[1].mark, Some("Turned off"));
        assert_eq!(off[1].action, Some("Turn on"));
        assert_eq!(here[2].mark, Some("Ready"));
        assert_eq!(here[2].action, None);
        assert_eq!(
            first_url("Opening browser… If it didn't open, visit: https://claude.ai/oauth/authorize?code=true&x=1 ").as_deref(),
            Some("https://claude.ai/oauth/authorize?code=true&x=1")
        );
        assert_eq!(first_url("no address here"), None);
        assert_ne!(Stage::Installing, Stage::SigningIn);
    }

    #[test]
    fn the_checklist_ticks_off_what_is_done_or_seen() {
        let fresh = checklist(&Facts::default(), true);
        assert_eq!(fresh.first().map(|i| i.step), Some(Step::Agents));
        assert!(fresh.iter().all(|i| !i.done));
        assert_eq!(fresh.last().map(|i| i.step), Some(Step::Permissions));
        assert!(
            checklist(&Facts::default(), false)
                .iter()
                .all(|i| i.step != Step::Permissions),
            "only a Mac asks for permissions"
        );
        let some = Facts {
            ready_agent: Some("Claude Code".into()),
            keys: true,
            seen: vec!["appearance".into()],
            ..Default::default()
        };
        let items = checklist(&some, true);
        let done: Vec<Step> = items.iter().filter(|i| i.done).map(|i| i.step).collect();
        assert_eq!(done, [Step::Agents, Step::Appearance, Step::Providers]);
        assert!(items[0].detail.starts_with("Claude Code is ready"));
    }
}
