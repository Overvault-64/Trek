//! Telemetry in the app (`trek_telemetry`): started at launch, the card that asks once
//! (after onboarding, never in a test or the verify profile, never with `DO_NOT_TRACK`), and
//! the names agents and tools are counted under. Settings › Privacy changes the answer
//! (`settings_view::privacy`); Help › Send Feedback… is `feedback`.

use crate::scale::text;
use crate::workspace::{Route, SettingsPage, Workspace};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, StyledExt as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::*;
use trek_core::AgentId;

const CARD_WIDTH: f32 = 400.;

/// What's shared, as the card and Settings › Privacy say it.
pub const SHARED: &str = "Anonymous usage counts (how often Trek opens, which agents and tools you use), crash and error reports, the app version, OS and architecture.";
/// What usage totals add, which have a yes of their own.
pub const TOTALS: &str = "Each day's token counts and their cost at API prices, by agent and model; which of Trek's features you use, how far setting up an agent got, and why a turn failed, in a word; how many projects, threads and agents you have, and your theme.";
/// `TOTALS` as a yes from before 0.4.84 covers it: without what was added then.
pub const TOTALS_BEFORE: &str = "Each day's token counts and their cost at API prices, by agent and model; which of Trek's features you use; how many projects, threads and agents you have, and your theme.";
/// What was added, under the totals' switch in Settings › Privacy for someone with such a yes.
pub const TOTALS_NEW: &str = "Trek can now also count how far setting up an agent got and why a turn failed, in a word: turn this off and on again to add them.";
/// What never is.
pub const NEVER: &str = "Prompts, code, file names, paths, transcripts, keys or account emails.";

/// Start telemetry for this run, once the workspace has read the settings. A send that
/// finishes redraws the windows (Settings › Privacy shows what went).
pub fn start(ws: &Entity<Workspace>, cx: &mut App) {
    let (channel, set_up_before) = {
        let s = &ws.read(cx).settings;
        (
            format!("{:?}", s.updates.channel).to_lowercase(),
            s.onboarding.completed,
        )
    };
    trek_telemetry::start(trek_telemetry::Start {
        data_dir: trek_core::paths::data_dir(),
        channel,
        set_up_before,
        os_version,
        scrubber: scrubber(ws.read(cx)),
    });
    // Sentry's reports, too, now the projects' folders are known.
    trek_telemetry::crashes::set_scrubber(scrubber(ws.read(cx)));
    // The day's `setup` waits for the agents to be looked for (`tell_setup`).
    if let Some(changes) = trek_telemetry::changes() {
        cx.spawn(async move |cx| {
            while changes.recv().await.is_ok() {
                cx.update(|cx| cx.refresh_windows());
            }
        })
        .detach();
    }
    ask_when_ready(ws.clone(), cx);
}

/// What takes paths, emails and secrets out of a report, knowing this user's projects.
pub fn scrubber(ws: &Workspace) -> trek_telemetry::Scrubber {
    let home = trek_core::paths::home();
    let data = trek_core::paths::data_dir();
    let logs = crate::logging::log_dir();
    let mut folders: Vec<std::path::PathBuf> = ws
        .settings
        .user_projects
        .iter()
        .chain(ws.settings.projects.keys())
        .map(std::path::PathBuf::from)
        .chain(ws.projects.iter().map(|p| p.path.clone()))
        .chain(ws.threads.iter().filter_map(|t| t.cwd.clone()))
        // Never the home folder itself, or a folder Trek's own are in: they'd hide everything.
        .filter(|p| *p != home && !data.starts_with(p) && !logs.starts_with(p))
        .collect();
    folders.sort();
    folders.dedup();
    let folders: Vec<String> = folders.iter().map(|p| p.display().to_string()).collect();
    trek_telemetry::Scrubber::new(
        Some(home.display().to_string()),
        vec![
            (logs.display().to_string(), "[Trek logs]"),
            (data.display().to_string(), "[Trek data]"),
        ],
        &folders,
        // None of its own: made once at launch, it reads them as it scrubs, so a value an
        // agent is given later in the run is taken out too.
        vec![],
        crate::share::render::redact_secrets,
    )
    .with_live_secrets()
    // The phone server logs who connects by name ("Toby's iPhone"), and the machines' names are
    // often their owners'.
    .with_names(
        ws.paired_devices()
            .into_iter()
            .map(|d| d.name)
            .chain(ws.machines.list.iter().map(|m| m.entry.name.clone())),
    )
}

/// The setup as it is now, for the day's `setup` event (with a yes to usage totals): once the
/// agents have been looked for, and each that answers over ACP has said whether it's signed in,
/// so the count is of agents that can answer.
pub fn tell_setup(ws: &Workspace) {
    if !ws.acp_probes_pending() {
        trek_telemetry::set_setup(setup(ws));
    }
}

/// The setup's few numbers.
fn setup(ws: &Workspace) -> trek_telemetry::Setup {
    use trek_core::settings::ThemeChoice;
    trek_telemetry::Setup {
        projects: ws.projects.len() as u32,
        threads: ws.threads.len() as u32,
        agents: ready_agents(ws),
        look: match ws.settings.appearance.theme {
            ThemeChoice::System => "system",
            ThemeChoice::Night => "night",
            ThemeChoice::Paper => "paper",
        }
        .to_string(),
        glass: ws.settings.appearance.glass,
        phone: ws.settings.mobile.enabled,
    }
}

/// The agents that can answer now: what's found ready (`ready_agents_found`), not the model
/// menu's list, which names Claude Code when nothing is, nor one the menu hides behind its
/// maker's CLI.
pub fn ready_agents(ws: &Workspace) -> u32 {
    ws.ready_agents_found()
        .iter()
        .filter(|a| !ws.shadowed_by_cli(a))
        .count() as u32
}

/// Trek is quitting: today's counts start on their way (`trek_telemetry::quit`). First of the
/// quit hooks, so they go while the rest are done; a first session is often the only one, and
/// what it counted would otherwise wait for a launch that may never come. The day's setup goes
/// with them if the agents were looked for, even with an ACP agent yet to answer (not ready yet).
pub fn quitting(cx: &App) {
    if let Some(global) = cx.try_global::<crate::workspace::GlobalWorkspace>() {
        let ws = global.0.read(cx);
        if !ws.agents.is_empty() {
            trek_telemetry::set_setup(setup(ws));
        }
    }
    trek_telemetry::quit();
}

/// The end of the workspace's quit: wait for today's counts to go, until `QUIT_SEND` after the
/// quit began (`trek_telemetry::quit_wait`). What hasn't gone by then goes at the next launch.
pub fn quit_wait() {
    trek_telemetry::quit_wait(QUIT_SEND);
}

/// How long a quit gives today's counts, from its start. Offline, a send fails at once; this is
/// for a slow connection.
const QUIT_SEND: std::time::Duration = std::time::Duration::from_millis(1500);

/// The OS version alone (`26.1`; on Windows `11 (26100)`), off the UI thread.
fn os_version() -> Option<String> {
    #[cfg(windows)]
    {
        let v = crate::system::windows_version();
        Some(v.strip_prefix("Windows ").map(str::to_string).unwrap_or(v))
    }
    #[cfg(target_os = "macos")]
    {
        trek_core::procs::command("sw_vers")
            .arg("-productVersion")
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|v| !v.is_empty())
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        None
    }
}

/// Holds the watch on the workspace until the card has been put up.
struct Asking {
    _watch: Option<Subscription>,
}

impl Global for Asking {}

/// Put the card up once, as soon as the main window is past onboarding.
fn ask_when_ready(ws: Entity<Workspace>, cx: &mut App) {
    if !asking() || try_ask(&ws, cx) {
        return;
    }
    let watch = cx.observe(&ws, |ws, cx| {
        if try_ask(&ws, cx) {
            cx.defer(|cx| cx.set_global(Asking { _watch: None }));
        }
    });
    cx.set_global(Asking {
        _watch: Some(watch),
    });
}

/// Whether there's nothing left to wait for: asked now, or no longer to be asked.
fn try_ask(ws: &Entity<Workspace>, cx: &mut App) -> bool {
    if !asking() {
        return true;
    }
    let w = ws.read(cx);
    if w.route == Route::Onboarding || w.settings.onboarding.due() {
        return false;
    }
    let Some(main) = w.main_window else {
        return false;
    };
    main.update(cx, |_, window, _| {
        window.on_next_frame(|window, cx| {
            if trek_telemetry::should_ask() {
                open_card(window, cx)
            } else if trek_telemetry::should_ask_totals() {
                open_totals_card(window, cx)
            }
        })
    })
    .is_ok()
}

/// There's a card to put up: the first one, or the one about usage totals for someone who
/// said yes before they existed.
fn asking() -> bool {
    trek_telemetry::should_ask() || trek_telemetry::should_ask_totals()
}

/// One of a card's two lines: a label over what it covers.
fn card_line(label: &'static str, text: &'static str, cx: &App) -> Div {
    v_flex()
        .gap(px(2.))
        .child(div().text_size(px(text::BODY)).font_medium().child(label))
        .child(
            div()
                .text_size(px(text::BODY))
                .line_height(relative(1.5))
                .text_color(cx.theme().muted_foreground)
                .child(text),
        )
}

/// The card for someone who already shares usage data: Trek can now add usage totals, which
/// their yes didn't cover. Either answer leaves what they share today as it is.
pub fn open_totals_card(window: &mut Window, cx: &mut App) {
    window.open_dialog(cx, move |dialog, _, cx| {
        let muted = cx.theme().muted_foreground;
        dialog
            .w(px(CARD_WIDTH))
            .close_button(false)
            .overlay_closable(false)
            .keyboard(false)
            .child(
                v_flex()
                    .id("totals-card")
                    .test_support()
                    .gap(px(14.))
                    .child(
                        v_flex()
                            .gap(px(4.))
                            .child(
                                div()
                                    .text_size(px(text::HEADING))
                                    .font_semibold()
                                    .child("Share usage totals too?"),
                            )
                            .child(
                                div()
                                    .text_size(px(text::BODY))
                                    .line_height(relative(1.5))
                                    .text_color(muted)
                                    .child("You already share anonymous usage data. Trek can now add totals that show how much it's used, and for what."),
                            ),
                    )
                    .child(card_line("Added with a yes", TOTALS, cx))
                    .child(card_line("Never shared", NEVER, cx))
                    .child(
                        div()
                            .text_size(px(text::LABEL))
                            .text_color(muted)
                            .child("Nothing from before today is sent. You can change this in Settings › Privacy."),
                    )
                    .child(
                        h_flex()
                            .pt(px(4.))
                            .gap(px(8.))
                            .justify_end()
                            .child(
                                Button::new("totals-no")
                                    .outline()
                                    .label("No")
                                    .on_click(|_, window, cx| answer_totals(false, window, cx)),
                            )
                            .child(
                                Button::new("totals-yes")
                                    .primary()
                                    .label("Yes")
                                    .on_click(|_, window, cx| answer_totals(true, window, cx)),
                            ),
                    ),
            )
    });
}

fn answer_totals(yes: bool, window: &mut Window, cx: &mut App) {
    trek_telemetry::set_totals(yes);
    window.close_dialog(cx);
    cx.refresh_windows();
}

/// The card: what's shared and what never is, Yes or No. It takes an answer (no ×, no click
/// beside it), and either is changed in Settings › Privacy.
pub fn open_card(window: &mut Window, cx: &mut App) {
    window.open_dialog(cx, move |dialog, _, cx| {
        let muted = cx.theme().muted_foreground;
        let line = |label: &'static str, text: &'static str| {
            v_flex()
                .gap(px(2.))
                .child(div().text_size(px(text::BODY)).font_medium().child(label))
                .child(
                    div()
                        .text_size(px(text::BODY))
                        .line_height(relative(1.5))
                        .text_color(muted)
                        .child(text),
                )
        };
        dialog
            .w(px(CARD_WIDTH))
            .close_button(false)
            .overlay_closable(false)
            .keyboard(false)
            .child(
                v_flex()
                    .id("consent-card")
                    .test_support()
                    .gap(px(14.))
                    .child(
                        v_flex()
                            .gap(px(4.))
                            .child(
                                div()
                                    .text_size(px(text::HEADING))
                                    .font_semibold()
                                    .child("Share anonymous usage data?"),
                            )
                            .child(
                                div()
                                    .text_size(px(text::BODY))
                                    .line_height(relative(1.5))
                                    .text_color(muted)
                                    .child("It shows what breaks and how many people use Trek."),
                            ),
                    )
                    .child(line("Shared", SHARED))
                    .child(line("And usage totals", TOTALS))
                    .child(line("Never shared", NEVER))
                    .child(
                        div()
                            .text_size(px(text::LABEL))
                            .text_color(muted)
                            .child("You can change this in Settings › Privacy."),
                    )
                    .child(
                        h_flex()
                            .pt(px(4.))
                            .gap(px(8.))
                            .justify_end()
                            .child(
                                Button::new("consent-no")
                                    .outline()
                                    .label("No")
                                    .on_click(|_, window, cx| answer(false, window, cx)),
                            )
                            .child(
                                Button::new("consent-yes")
                                    .primary()
                                    .label("Yes")
                                    .on_click(|_, window, cx| answer(true, window, cx)),
                            ),
                    ),
            )
    });
}

fn answer(yes: bool, window: &mut Window, cx: &mut App) {
    trek_telemetry::set_consent(yes);
    window.close_dialog(cx);
    cx.refresh_windows();
}

/// Go to Settings › Privacy in the main window.
pub fn open_settings(ws: &Entity<Workspace>, cx: &mut App) {
    ws.update(cx, |ws, cx| {
        ws.navigate(Route::Settings(SettingsPage::Privacy), cx)
    });
}

/// The name an agent is counted under: the built-in agents' and the registry's own ids, and a
/// provider Trek knows. One the user named (their own command, a custom endpoint) is `other`.
pub fn agent_name(agent: &AgentId, ws: &Workspace) -> String {
    match agent {
        AgentId::Acp(id) => {
            let known =
                trek_core::catalog::ACP_AGENTS
                    .iter()
                    .any(|a| a.id == id.as_str())
                    || ws.settings.added_agents.iter().any(|a| {
                        a.id == *id && a.source == trek_core::registry::AgentSource::Registry
                    });
            if known {
                agent.key()
            } else {
                "acp:other".into()
            }
        }
        AgentId::Direct(id) => {
            let known = id == "mock"
                || trek_core::catalog::DIRECT_PROVIDERS
                    .iter()
                    .any(|p| p.id == id.as_str());
            if known {
                agent.key()
            } else {
                "direct:other".into()
            }
        }
        _ => agent.key(),
    }
}

/// One more message to `thread`'s agent today (with the user's yes).
pub fn count_agent(ws: &Workspace, thread: &str) {
    if let Some(t) = ws.thread(thread) {
        trek_telemetry::count(trek_telemetry::Feature::Agent, &agent_name(&t.agent, ws));
    }
}

/// One more of something done in Trek today, by Trek's own name for it (with a yes to usage
/// totals): `thread-started`, `note-created`…
pub fn count_action(name: &str) {
    trek_telemetry::count(trek_telemetry::Feature::Action, name);
}

/// A turn failed (with a yes to usage totals): `turn-failed`, and `turn-failed:<why>` with the
/// rough reason (`failure_reason`). What it ended on is read here and never sent.
pub fn count_failed_turn(ended_on: Option<&str>) {
    count_action("turn-failed");
    count_action(&format!("turn-failed:{}", failure_reason(ended_on)));
}

/// What kind of failure `ended_on` (the turn's last error) says, by Trek's own word:
/// `not_signed_in` (the agent's sign-in is gone), `network` (the provider couldn't be reached)
/// or `other`.
pub fn failure_reason(ended_on: Option<&str>) -> &'static str {
    use trek_core::recover::{Failure, classify};
    match ended_on {
        Some(text) if crate::workspace::signed_out(text) => "not_signed_in",
        Some(text) if classify(text) == Failure::Network => "network",
        _ => "other",
    }
}

/// A step of the new-thread screen's setup, when no agent can answer yet (with a yes to usage
/// totals): `setup-<step>` (`setup-shown`, `setup-start:free`, `setup-ready:codex`…), so where a
/// first session stops can be seen. Whether it was counted.
pub fn count_setup_step(step: &str) -> bool {
    trek_telemetry::count(trek_telemetry::Feature::Action, &format!("setup-{step}"))
}

/// A setup step about `agent` (`setup_step_of`).
pub fn count_setup_step_of(step: &str, agent: &AgentId) {
    count_setup_step(&setup_step_of(step, agent));
}

/// `<step>:<agent>`, the agent by Trek's own key, and the free start as `free`.
fn setup_step_of(step: &str, agent: &AgentId) -> String {
    let name = if *agent == crate::setup::free_agent() {
        "free".to_string()
    } else {
        agent.key()
    };
    format!("{step}:{name}")
}

/// The name a model's tokens are summed under: the provider's own id for a model Trek has a
/// price for, else `other` (a model the user named, or one on their own computer, is never sent).
pub fn model_name(model: Option<&str>, agent: &AgentId) -> String {
    model
        .and_then(|m| trek_core::pricing::price(m, agent))
        .map(|(p, _)| p.model.to_ascii_lowercase())
        .filter(|m| {
            m.len() <= 48
                && m.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "-_.:".contains(c))
        })
        .unwrap_or_else(|| "other".into())
}

/// What a turn used, for the day's totals (with a yes to usage totals): the tokens, and their
/// cost at API prices where one is known. Never the thread, its project or anything said in it.
pub fn count_tokens(
    ws: &Workspace,
    agent: &AgentId,
    model: Option<&str>,
    tokens: &trek_core::TokenUsage,
    cost: Option<trek_core::UsageCost>,
) {
    let used = trek_telemetry::Tokens {
        input: tokens.input,
        output: tokens.output,
        cache_read: tokens.cache_read,
        cache_write: tokens.cache_write,
        cost_micros: cost
            .map(|c| (c.usd.max(0.) * 1_000_000.).round() as u64)
            .unwrap_or(0),
        ..Default::default()
    };
    trek_telemetry::tokens(
        &agent_name(agent, ws),
        &model_name(model, agent),
        &used,
        cost.is_some(),
    );
}

/// One more opening of `tool` today (with the user's yes).
pub fn count_tool(tool: crate::workspace::PanelTool) {
    use crate::workspace::PanelTool;
    let name = match tool {
        PanelTool::Git => "git",
        PanelTool::Explorer => "explorer",
        PanelTool::Terminal => "terminal",
        PanelTool::Browser => "browser",
        PanelTool::SideChat => "side-chat",
        PanelTool::Simulator => "simulator",
        PanelTool::Android => "android",
        PanelTool::Phone => "iphone",
        PanelTool::Plugin => "plugin",
    };
    trek_telemetry::count(trek_telemetry::Feature::Tool, name);
}

#[cfg(test)]
mod tests {
    // Not `super::*`: GPUI's `test` attribute would come with it.
    use super::{NEVER, SHARED};

    #[test]
    fn the_card_names_what_never_leaves() {
        for never in [
            "Prompts",
            "code",
            "file names",
            "paths",
            "transcripts",
            "keys",
            "account emails",
        ] {
            assert!(NEVER.contains(never), "{never}");
        }
        for totals in ["token counts", "cost at API prices", "features"] {
            assert!(super::TOTALS.contains(totals), "{totals}");
        }
        for shared in [
            "usage counts",
            "crash",
            "error reports",
            "version",
            "OS",
            "architecture",
        ] {
            assert!(SHARED.contains(shared), "{shared}");
        }
    }

    #[test]
    fn the_setup_steps_are_named_by_trek_never_by_the_user() {
        use super::setup_step_of;
        use trek_core::AgentId;
        assert_eq!(
            setup_step_of("start", &crate::setup::free_agent()),
            "start:free"
        );
        assert_eq!(
            setup_step_of("ready", &AgentId::ClaudeCode),
            "ready:claude-code"
        );
        assert_eq!(
            setup_step_of("installed", &AgentId::Codex),
            "installed:codex"
        );
        // The longest still fits the totals' names (48 plain characters).
        for step in [
            "start",
            "installed",
            "ready",
            "cancelled",
            "terminal",
            "failed",
        ] {
            for agent in [
                AgentId::ClaudeCode,
                AgentId::Codex,
                crate::setup::free_agent(),
            ] {
                let name = format!("setup-{}", setup_step_of(step, &agent));
                assert!(
                    name.len() <= 48
                        && name.chars().all(|c| c.is_ascii_lowercase()
                            || c.is_ascii_digit()
                            || "-_.:".contains(c)),
                    "{name}"
                );
            }
        }
    }

    #[test]
    fn a_failed_turn_is_counted_by_a_rough_reason_never_its_words() {
        use super::failure_reason;
        assert_eq!(
            failure_reason(Some(
                "Not logged in · Please run /login\n\nSign in to Claude Code in Settings › Agents."
            )),
            "not_signed_in"
        );
        assert_eq!(
            failure_reason(Some("API Error: Connection error. getaddrinfo ENOTFOUND")),
            "network"
        );
        for other in [
            Some("Your credit balance is too low to access the Anthropic API."),
            Some("The agent stopped unexpectedly."),
            None,
        ] {
            assert_eq!(failure_reason(other), "other", "{other:?}");
        }
    }
}
