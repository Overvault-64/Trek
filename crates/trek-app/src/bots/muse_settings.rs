//! Muse using Trek, in Muse's settings: the steps that connect it, how the line stands, and what
//! it may do (`workspace::muse_control`, docs/muse.md).

use super::{BotsView, caption, control_row, section};
use crate::scale::{radius, text};
use crate::ui;
use crate::workspace::Workspace;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use trek_core::bots::muse_control::{self as control, Control, Mode};
use trek_core::bots::{Bot, muse_link::State, reply};

/// Put Muse's key on the clipboard, and clear it after a minute if it's still there. On macOS it's
/// kept from clipboard history too.
fn copy_key(key: String, cx: &mut App) {
    #[cfg(target_os = "macos")]
    {
        let _ = cx;
        crate::settings_view::passwords::copy_concealed(&key);
    }
    #[cfg(not(target_os = "macos"))]
    {
        cx.write_to_clipboard(ClipboardItem::new_string(key.clone()));
        cx.spawn(async move |cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_secs(60))
                .await;
            cx.update(|cx| {
                let now = cx.read_from_clipboard().and_then(|c| c.text());
                if now.as_deref() == Some(key.as_str()) {
                    cx.write_to_clipboard(ClipboardItem::new_string(String::new()));
                }
            });
        })
        .detach();
    }
}

/// Over a message Muse sent, where the user's have nothing.
pub(crate) fn from_muse(ws: &Workspace, ix: usize, cx: &App) -> AnyElement {
    h_flex()
        .id(("from-muse", ix))
        .test_support()
        .gap(px(6.))
        .text_size(px(text::LABEL))
        .text_color(cx.theme().muted_foreground)
        .children(ws.muse_bot().map(|b| super::avatar(b, 16.)))
        .child("From Muse")
        .into_any_element()
}

/// How the line stands, in words, and whether that's good, wrong, or on its way.
pub(crate) fn words(state: &State) -> (String, Option<bool>) {
    match state {
        State::Connecting => ("Connecting…".into(), None),
        State::Connected => ("Connected".into(), Some(true)),
        State::Refused => (
            "The Worker has another key. Deploy it again.".into(),
            Some(false),
        ),
        State::Locked => ("macOS needs your permission to read its keys.".into(), None),
        State::NotThere => ("Trek's Worker isn't at that address.".into(), Some(false)),
        State::Unreachable(why) => (format!("Can't reach the Worker: {why}."), Some(false)),
        State::Replaced => (
            "Another Trek is connected with these keys.".into(),
            Some(false),
        ),
    }
}

impl BotsView {
    /// Muse's part of its settings: Trek, as Muse's tool.
    pub(super) fn muse_control_section(
        &self,
        bot: &Bot,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut out = vec![section("Let Muse use Trek", cx)];
        match bot.control.as_ref().filter(|c| c.on) {
            None => out.extend(self.muse_steps(cx)),
            Some(c) => {
                out.extend(self.muse_line(c, cx));
                out.extend(self.muse_access(c, cx));
            }
        }
        out
    }

    /// What it takes to connect them.
    fn muse_steps(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let ready = self.muse_has_address(cx);
        let mut out = vec![control_row(
            "1. Deploy the Worker",
            "It links Muse to Trek from your own Cloudflare account.",
            self.deploy_buttons(!ready, cx),
            cx,
        )];
        out.extend(self.deploy_view(cx));
        out.extend([
            v_flex()
                .gap(px(8.))
                .child(
                    div()
                        .text_size(px(text::BODY))
                        .font_weight(FontWeight::MEDIUM)
                        .child(match ready {
                            true => "2. Check the address",
                            false => "2. The address it prints",
                        }),
                )
                .child(
                    div()
                        .id("muse-worker")
                        .test_support()
                        .child(self.fields.worker.view("Worker address")),
                )
                .into_any_element(),
            h_flex()
                .w_full()
                .items_start()
                .gap(px(10.))
                .child(
                    Button::new("muse-on")
                        .small()
                        .map(|b| if ready { b.primary() } else { b.outline() })
                        .label("Turn on")
                        .on_click(cx.listener(|this, _, _, cx| {
                            let address = this.fields.worker.value(cx);
                            this.muse_turn_on(&address, cx);
                        })),
                )
                .children(self.muse_error(cx))
                .into_any_element(),
        ]);
        out
    }

    /// What went wrong with the last press, beside the button (it wraps there).
    fn muse_error(&self, cx: &App) -> Option<AnyElement> {
        let error = self.replies_error.clone()?;
        let error = div()
            .id("muse-error")
            .test_support()
            .flex_1()
            .min_w_0()
            .pt(px(2.))
            .text_size(px(text::LABEL))
            .text_color(crate::palette::failed(cx))
            .child(error);
        Some(error.into_any_element())
    }

    /// How the line stands, and what to give Muse.
    fn muse_line(&self, c: &Control, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (state, test) = {
            let muse = &self.workspace.read(cx).bots.muse;
            (muse.state.clone(), muse.test.clone())
        };
        let state = state.unwrap_or(State::Connecting);
        let (said, good) = words(&state);
        let muted = cx.theme().muted_foreground;
        let connected = state == State::Connected;
        let tone = match good {
            Some(true) => cx.theme().success,
            Some(false) => crate::palette::failed(cx),
            None => muted,
        };
        let status = h_flex()
            .id("muse-state")
            .test_support()
            .w_full()
            .gap(px(10.))
            .child(div().flex_none().size(px(7.)).rounded_full().bg(tone))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(px(text::BODY))
                            .font_weight(FontWeight::MEDIUM)
                            .child(said),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(text::LABEL))
                            .text_color(muted)
                            .child(reply::host(&c.worker)),
                    ),
            )
            .when(state == State::Refused, |el| {
                el.child(self.deploy_buttons(true, cx))
            })
            .when(state == State::Locked, |el| {
                el.child(
                    Button::new("muse-unlock")
                        .small()
                        .primary()
                        .label("Allow access")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.workspace.update(cx, |ws, cx| ws.muse_unlock(cx));
                        })),
                )
            })
            .child(
                Button::new("muse-off")
                    .small()
                    .outline()
                    .label("Turn off")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.replies_error = None;
                        this.deploy = None;
                        this.workspace.update(cx, |ws, cx| ws.muse_off(cx));
                    })),
            )
            .into_any_element();

        let message = control::message_for_muse(&c.worker);
        let give = [
            control_row(
                "Message for Muse",
                "Send it in Muse's chat. It asks Muse to add Trek.",
                Button::new("muse-copy-message")
                    .small()
                    .outline()
                    .label("Copy")
                    .on_click(move |_, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(message.clone()))
                    })
                    .into_any_element(),
                cx,
            ),
            control_row(
                "Key",
                "Paste it only where Muse asks for it securely, never in the chat.",
                h_flex()
                    .gap(px(6.))
                    .child(
                        Button::new("muse-replace")
                            .small()
                            .ghost()
                            .label("Replace")
                            .on_click(cx.listener(|this, _, _, cx| {
                                let done =
                                    this.workspace.update(cx, |ws, cx| ws.muse_replace_keys(cx));
                                this.replies_error = done.err();
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("muse-copy-key")
                            .small()
                            .outline()
                            .label("Copy")
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(key) = this.workspace.read(cx).muse_key() {
                                    copy_key(key, cx);
                                }
                            })),
                    )
                    .into_any_element(),
                cx,
            ),
            control_row(
                "Always allow this site",
                "Pick this when Muse asks to contact your address, or it asks every time. It covers only that address.",
                div()
                    .id("muse-always-allow")
                    .test_support()
                    .into_any_element(),
                cx,
            ),
            control_row(
                "Test",
                match &test {
                    None => "Calls Trek as Muse would, with its key.".to_string(),
                    Some(None) => "Calling Trek…".into(),
                    Some(Some(Ok(took))) => {
                        format!("It works: {} ms there and back.", took.as_millis())
                    }
                    Some(Some(Err(why))) => why.clone(),
                },
                Button::new("muse-test")
                    .small()
                    .outline()
                    .label("Test")
                    .loading(test == Some(None))
                    .disabled(!connected)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.workspace.update(cx, |ws, cx| ws.muse_test(cx));
                    }))
                    .into_any_element(),
                cx,
            ),
        ];
        std::iter::once(status)
            .chain(self.deploy_view(cx))
            .chain(give)
            .chain(self.muse_error(cx))
            .collect()
    }

    /// What it may do, and where.
    fn muse_access(&self, c: &Control, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let ws = self.workspace.clone();
        let modes = [Mode::Read, Mode::Start].map(|m| (m, m.label())).to_vec();
        let starts = c.mode == Mode::Start;
        let mut out = vec![
            section("Muse may", cx),
            // In a row, so it's as wide as its two words.
            h_flex()
                .id("muse-mode")
                .test_support()
                .child(ui::segmented(
                    "muse-mode-pick",
                    modes,
                    c.mode,
                    move |mode, _, cx| ws.update(cx, |ws, cx| ws.muse_set_mode(mode, cx)),
                    cx,
                ))
                .into_any_element(),
            section("In these projects", cx),
        ];
        let projects: Vec<_> = (self.workspace.read(cx).workspace_projects())
            .into_iter()
            .map(|p| (p.name.clone(), p.path.clone()))
            .collect();
        if projects.is_empty() {
            out.push(caption("Open a project in Trek first.", cx));
        } else {
            let sees =
                "In those switched on, Muse can read thread titles and what your agents say.";
            out.push(caption(sees, cx));
        }
        let line = cx.theme().foreground.opacity(0.08);
        for (n, (name, path)) in projects.into_iter().enumerate() {
            let (on, always) = (c.allows(&path), c.starts_freely(&path));
            let (pick, free) = (path.clone(), path.clone());
            let row = control_row(
                name,
                trek_core::paths::tildify(&path),
                Switch::new(("muse-project", n))
                    .checked(on)
                    .small()
                    .on_click(cx.listener(move |this, on: &bool, _, cx| {
                        let on = *on;
                        this.workspace
                            .update(cx, |ws, cx| ws.muse_set_project(&pick, on, cx));
                    }))
                    .into_any_element(),
                cx,
            );
            out.push(
                v_flex()
                    .id(("muse-project-row", n))
                    .test_support()
                    .w_full()
                    .gap(px(8.))
                    .p(px(10.))
                    .rounded(px(radius::CARD))
                    .border_1()
                    .border_color(line)
                    .child(row)
                    .when(on && starts, |el| {
                        el.child(
                            h_flex()
                                .gap(px(16.))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_size(px(text::LABEL))
                                        .text_color(cx.theme().muted_foreground)
                                        .child("Start threads without asking me"),
                                )
                                .child(
                                    Switch::new(("muse-always", n))
                                        .checked(always)
                                        .small()
                                        .on_click(cx.listener(move |this, on: &bool, _, cx| {
                                            let on = *on;
                                            this.workspace.update(cx, |ws, cx| {
                                                ws.muse_set_always(&free, on, cx)
                                            });
                                        })),
                                ),
                        )
                    })
                    .into_any_element(),
            );
        }
        out
    }
}
