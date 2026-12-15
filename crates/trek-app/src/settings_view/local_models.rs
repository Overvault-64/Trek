//! Settings › Models, its second half: the model servers on this computer, as onboarding's step
//! shows them: running (with how many models it serves, and a switch for using it), installed
//! and not running (Start), or not installed (Get).

use super::connections::Tone;
use super::{Probe, SettingsView};
use crate::onboarding::{LocalServer, scan_local};
use crate::ui;
use crate::ui::Tip as _;
use crate::workspace::{SettingsSection, WorkspaceEvent};
use gpui_kit::component::button::Button;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{IconName, Sizable as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::collections::HashSet;
use trek_core::AgentId;

/// What the page reads off the main thread: which servers' command-line tools are installed, and
/// where Ollama answers (`OLLAMA_HOST`).
#[derive(Clone, Default)]
pub(super) struct LocalProbe {
    clis: HashSet<String>,
    ollama: String,
}

impl LocalProbe {
    pub(super) fn read() -> Self {
        Self {
            clis: crate::onboarding::installed_local_clis(),
            ollama: trek_core::detect::ollama_base(),
        }
    }
}

/// Ollama's address as the page says it, when it isn't the usual one.
fn unusual_address(base: &str) -> Option<String> {
    let usual = trek_core::detect::ollama_base_from(None);
    (!base.is_empty() && base != usual).then(|| {
        base.trim_end_matches("/v1")
            .trim_start_matches("http://")
            .to_string()
    })
}

impl SettingsView {
    pub(super) fn local_models_section(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let ws = self.workspace.read(cx);
        let detecting = ws.detecting;
        let probe: &Probe<LocalProbe> = &self.local;
        let read = probe.value.clone().unwrap_or_default();
        let servers = scan_local(&ws.agents, &read.clis, &ws.settings.disabled_agents);
        let mut out = vec![self.section(
            Some(SettingsSection::LocalModels),
            &format!("On {}", crate::words::words().this_computer),
            "Trek finds these by itself when they're running.",
            cx,
        )];
        let address = unusual_address(&read.ollama);
        let rows = servers
            .into_iter()
            .map(|s| self.local_row(s, address.as_deref(), cx))
            .collect();
        out.push(ui::group(rows, cx));
        out.push(
            h_flex()
                .pt_3()
                .child(
                    Button::new("rescan-local")
                        .small()
                        .outline()
                        .loading(detecting)
                        .icon(IconName::RefreshCw)
                        .label("Scan again")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.local.invalidate();
                            this.workspace.update(cx, |ws, cx| ws.detect_agents(cx));
                            cx.notify();
                        })),
                )
                .into_any_element(),
        );
        out
    }

    fn local_row(
        &self,
        s: LocalServer,
        address: Option<&str>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = s.id;
        let agent = AgentId::Direct(id.into());
        let key = agent.key();
        let at = address.filter(|_| id == "ollama");
        let (tone, words, detail): (Tone, &str, Option<String>) = if s.running {
            match (s.models.len(), s.enabled) {
                (0, _) => (Tone::NeedsYou, "No models yet", Some(s.get_a_model())),
                (n, on) => {
                    let mut what = match n {
                        1 => "1 model".to_string(),
                        n => format!("{n} models"),
                    };
                    if let Some(at) = at {
                        what = format!("{what}, at {at}");
                    }
                    let (tone, words) = if on {
                        (Tone::Good, "Ready")
                    } else {
                        (Tone::Quiet, "Off")
                    };
                    (tone, words, Some(what))
                }
            }
        } else if !s.enabled {
            (Tone::Quiet, "Off", Some("Not running".into()))
        } else if s.installed {
            (Tone::Quiet, "Installed, not running", None)
        } else {
            (Tone::Quiet, "Not installed", None)
        };
        // Which models, for whoever wants to know.
        #[cfg(any(test, feature = "test-support"))]
        super::shown::text(&s.models.join(", "));
        let title = Self::model_title(
            &agent,
            s.name.replace(" / ", " or "),
            div()
                .id(SharedString::from(format!("local-{id}-models")))
                .when(!s.models.is_empty(), |el| el.tip(s.models.join(", ")))
                .child(Self::status_line(
                    SharedString::from(format!("local-{id}-status")),
                    tone,
                    words,
                    detail,
                    cx,
                ))
                .into_any_element(),
            cx,
        );
        // Using it is the user's choice for as long as it's up, and stays theirs while it's off.
        let control = if s.running || !s.enabled {
            let ws = self.workspace.clone();
            let toggle = Switch::new(SharedString::from(format!("local-{id}-on")))
                .checked(s.enabled)
                .on_click(move |on: &bool, _, cx| {
                    let (key, on) = (key.clone(), *on);
                    ws.update(cx, |ws, cx| {
                        ws.settings.disabled_agents.retain(|d| *d != key);
                        if !on {
                            ws.settings.disabled_agents.push(key);
                        }
                        ws.save_settings(cx);
                    })
                });
            div()
                .id(SharedString::from(format!("local-{id}-use")))
                .test_support()
                .child(toggle)
                .into_any_element()
        } else if s.installed {
            match s.start_command() {
                Some(command) => Button::new(SharedString::from(format!("local-{id}-start")))
                    .small()
                    .outline()
                    .label("Start")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.workspace.update(cx, |_, cx| {
                            cx.emit(WorkspaceEvent::RunInTerminal {
                                command: command.to_string(),
                                cwd: None,
                            })
                        })
                    }))
                    .into_any_element(),
                None => div().into_any_element(),
            }
        } else {
            let url = s.download();
            Button::new(SharedString::from(format!("local-{id}-get")))
                .small()
                .outline()
                .label("Get…")
                .accessibility_label(format!("Get {}", s.name))
                .on_click(move |_, _, cx| cx.open_url(url))
                .into_any_element()
        };
        Self::row(title, "", control, cx)
    }
}
