//! What the Usage card and the context card draw alike for a plan's limits: a provider's header
//! and the mark of an even pace on a limit's bar.

use crate::scale::{text, to_rems};
use crate::ui::{self, Tip as _};
use gpui_kit::component::{ActiveTheme as _, StyledExt as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use trek_core::AgentId;

/// A provider's header: its logo and name, the account's label ("Default", "Work") and its plan.
pub fn provider_header(
    agent: &AgentId,
    label: Option<String>,
    plan: Option<String>,
    cx: &App,
) -> Div {
    let muted = cx.theme().muted_foreground;
    h_flex()
        .gap_2()
        .child(ui::agent_logo(agent, px(16.), cx))
        .child(
            div()
                .text_size(to_rems(text::LABEL))
                .font_medium()
                .child(agent.display_name()),
        )
        .when_some(label, |el, label| {
            el.child(
                div()
                    .id("usage-account-name")
                    .tip(label.clone())
                    .min_w_0()
                    .truncate()
                    .text_size(to_rems(text::LABEL))
                    .text_color(muted)
                    .child(label),
            )
        })
        .child(div().flex_1())
        .when_some(plan, |el, p| {
            el.child(
                div()
                    .text_size(to_rems(text::META))
                    .text_color(muted)
                    .child(p),
            )
        })
}

/// Where an even pace would have a limit's window by now (`trek_agents::limits::pace`), as a
/// share of its bar: a fill past it is running ahead. For a bar positioned `relative`.
pub fn pace_mark(pace: f32, cx: &App) -> Div {
    div()
        .absolute()
        .top(px(-2.))
        .bottom(px(-2.))
        .left(relative(pace))
        .w(px(1.5))
        .bg(cx.theme().foreground.opacity(0.55))
}
