use crate::{Icon, IconName, Sizable, Size};
use gpui::{
    App, Hsla, IntoElement, ParentElement, RenderOnce, Styled as _, Transformation, Window, div,
    ease_in_out, percentage, prelude::FluentBuilder as _,
};
use instant::{Duration, Instant};
use std::sync::LazyLock;

/// A cycling loading spinner.
#[derive(IntoElement)]
pub struct Spinner {
    size: Size,
    icon: Icon,
    speed: Duration,
    easing: Box<dyn Fn(f32) -> f32>,
    color: Option<Hsla>,
}

impl Spinner {
    /// Create a new loading spinner.
    pub fn new() -> Self {
        Self {
            size: Size::Medium,
            speed: Duration::from_secs_f64(0.8),
            easing: Box::new(ease_in_out),
            icon: Icon::new(IconName::Loader),
            color: None,
        }
    }

    /// Set specified icon for the spinner.
    ///
    /// Default is [`IconName::Loader`].
    ///
    /// Please ensure the icon used is suitable for a loading spinner.
    pub fn icon(mut self, icon: impl Into<Icon>) -> Self {
        self.icon = icon.into();
        self
    }

    /// Set the icon color.
    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }

    /// Set the easing function.
    pub fn ease(mut self, easing: impl Fn(f32) -> f32 + 'static) -> Self {
        self.easing = Box::new(easing);
        self
    }
}

impl Sizable for Spinner {
    fn with_size(mut self, size: impl Into<Size>) -> Self {
        self.size = size.into();
        self
    }
}

/// Trek: how often it's painted: about each frame of a 60 Hz display, as its spokes are a good
/// part of a turn apart.
const EVERY: Duration = Duration::from_millis(15);

impl RenderOnce for Spinner {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (speed, easing) = (self.speed, self.easing);
        // Trek: it turns by itself (`Window::paint_live`), from a clock all spinners share, so
        // neither the view it's in nor any around it is drawn again for it.
        let turn = move || {
            static START: LazyLock<Instant> = LazyLock::new(Instant::now);
            let round = speed.as_nanos().max(1);
            let into = (START.elapsed().as_nanos() % round) as f32 / round as f32;
            Transformation::rotate(percentage(easing(into.min(1.)).clamp(0., 1.)))
        };
        div()
            .child(
                self.icon
                    .with_size(self.size)
                    .when_some(self.color, |this, color| this.text_color(color))
                    .when(!cx.reduce_motion(), |this| this.turning(EVERY, turn)),
            )
            .into_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Render, TestAppContext, px, size};

    struct SpinnerHost;

    impl Render for SpinnerHost {
        fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            Spinner::new()
        }
    }

    #[gpui::test]
    fn reduced_motion_spinner_is_static_and_requests_no_frame(cx: &mut TestAppContext) {
        cx.update(|cx| cx.set_reduce_motion(true));
        let window = cx.open_window(size(px(100.), px(100.)), |_, _| SpinnerHost);
        cx.run_until_parked();

        assert_eq!(
            window
                .update(cx, |_, window, cx| window.simulate_next_frame(cx))
                .unwrap(),
            0
        );
    }
}
