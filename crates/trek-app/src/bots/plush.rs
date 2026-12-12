//! Small, independently ticking portraits. Coordinates are fractions of the portrait.
use super::*;
use std::time::{Duration, Instant};

pub(super) const COLORS: [(&str, u32, u32); 8] = [
    ("Iris", 0xdbcaff, 0x8967dc),
    ("Mint", 0xb5f7de, 0x35ae95),
    ("Rose", 0xffcce3, 0xe5669a),
    ("Sky", 0xbcecff, 0x509ade),
    ("Pear", 0xe8f7ae, 0x91b951),
    ("Butter", 0xfff6bc, 0xd7bf49),
    ("Lagoon", 0xa6f5f8, 0x36aabc),
    ("Lilac", 0xf4ceff, 0xb076d4),
];

pub(super) fn tint(bot: &Bot, fallback: Hsla) -> Hsla {
    match bot.avatar() {
        Avatar::Pal(n) => rgb(COLORS[Avatar::palette(n) as usize].2).into(),
        _ => fallback,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Mood {
    Idle,
    Thinking,
    Working,
    Alert,
    Happy,
    Sad,
}

pub(super) fn mood(bot: &Bot, status: Status, ws: &Workspace) -> Mood {
    if let Some(t) = &bot.trek {
        let groups = ws.bot_group_threads(&bot.id);
        let ids = || t.threads.iter().rev().chain(groups.iter());
        if status == Status::Working
            && let Some(id) = ids().find(|id| ws.thread_state(id) == ThreadState::Working)
            && turns(&ws.bot_transcript(id))
                .last()
                .is_some_and(|task| task.steps.is_empty() && task.answer.is_empty())
        {
            return Mood::Thinking;
        }
        if matches!(status, Status::NeedsYou | Status::Done)
            && ids()
                .find(|id| ws.thread(id).is_some())
                .is_some_and(|id| ws.thread_state(id) == ThreadState::Failed)
        {
            return Mood::Sad;
        }
    }
    match status {
        Status::Working => Mood::Working,
        Status::NeedsYou => Mood::Alert,
        Status::Done => Mood::Happy,
        _ => Mood::Idle,
    }
}

#[derive(IntoElement)]
struct Portrait {
    n: u8,
    size: f32,
    mood: Mood,
}
struct Live {
    portrait: Portrait,
    start: Instant,
    pat: Option<Instant>,
    hover: bool,
    pending: bool,
    _visibility: Subscription,
    center: std::rc::Rc<std::cell::Cell<Option<Point<Pixels>>>>,
}
impl RenderOnce for Portrait {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = SharedString::from(format!("plush-{}-{}-{:?}", self.n, self.size, self.mood));
        window.use_keyed_state(key, cx, move |window, cx: &mut Context<Live>| Live {
            _visibility: {
                let view = cx.weak_entity();
                window.observe_window_visibility(move |_, _, cx| {
                    let _ = view.update(cx, |_, cx| cx.notify());
                })
            },
            portrait: self,
            start: Instant::now(),
            pat: None,
            hover: false,
            pending: false,
            center: Default::default(),
        })
    }
}
impl Render for Live {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let moving = window.is_visible() && crate::motion::enabled(cx);
        // Only a rendered portrait can schedule the next tick. The timer holds a weak view.
        if moving && !self.pending {
            self.pending = true;
            // Align deadlines so a roster repaints together. Only the pressed
            // portrait needs intermediate frames during its short bounce.
            static CLOCK: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
            let now = CLOCK.get_or_init(Instant::now).elapsed().as_millis() as u64;
            let period = if self.pat.is_some_and(|at| at.elapsed().as_millis() < 680) {
                40
            } else {
                120
            };
            let delay = period - now % period;
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(delay))
                    .await;
                let _ = this.update(cx, |v, cx| {
                    v.pending = false;
                    cx.notify()
                });
            })
            .detach();
        }
        let Portrait { n, size, mood } = self.portrait;
        let t = if moving {
            self.start.elapsed().as_secs_f32() + n as f32 * 0.73
        } else {
            0.
        };
        let pat = if moving {
            self.pat
                .map_or(1., |at| (at.elapsed().as_secs_f32() / 0.68).min(1.))
        } else {
            1.
        };
        let center = self.center.clone();
        let look = center
            .get()
            .filter(|_| moving)
            .map(|c| {
                let delta = window.mouse_position() - c;
                (f32::from(delta.x) / size, f32::from(delta.y) / size)
            })
            .filter(|(x, y)| x.abs() < 3. && y.abs() < 3.);
        div()
            .id("plush")
            .relative()
            .child(
                canvas(
                    move |bounds, _, _| center.set(Some(bounds.center())),
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .size(px(size))
            .flex_none()
            .on_hover(cx.listener(|v, on: &bool, _, cx| {
                v.hover = *on;
                cx.notify()
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, _, _, cx| {
                    v.pat = Some(Instant::now());
                    cx.notify()
                }),
            )
            .child(draw(n, size, mood, t, self.hover, pat, look))
    }
}

pub(super) fn portrait(a: &Avatar, size: f32, mood: Mood) -> AnyElement {
    match a {
        Avatar::Pal(n) => Portrait { n: *n, size, mood }.into_any_element(),
        _ => avatar_of(a, size),
    }
}

pub(super) fn draw(
    n: u8,
    s: f32,
    mood: Mood,
    t: f32,
    hover: bool,
    pat: f32,
    look: Option<(f32, f32)>,
) -> Div {
    let shape = Avatar::shape(n);
    let palette = Avatar::palette(n);
    // The transparent border leaves space for the ends of the fibers.
    let patch = |x: f32, y: f32, w: f32, h: f32, body: bool| {
        let (w, h) = (w * s * 1.12, h * s * 1.12);
        img(super::coat::coat(palette, body))
            .absolute()
            .left(px(x * s - w / 2.))
            .top(px(y * s - h / 2.))
            .w(px(w))
            .h(px(h))
            .object_fit(ObjectFit::Fill)
    };
    let hop = (pat * std::f32::consts::PI).sin().max(0.);
    let beat = (t * match mood {
        Mood::Working => 6.,
        Mood::Alert => 4.,
        _ => 2.4,
    })
    .sin();
    let breath = beat * 0.023 + hop * 0.09;
    let ball = |x: f32, y: f32, w: f32, h: f32| {
        div()
            .absolute()
            .left(px((x - w / 2.) * s))
            .top(px((y - h / 2.) * s))
            .w(px(w * s))
            .h(px(h * s))
            .rounded_full()
    };
    let fur = |x: f32, y: f32, w: f32, h: f32| patch(x, y - breath, w, h, false);
    let mut body = div()
        .relative()
        .size(px(s))
        .flex_none()
        .child(ball(0.5, 0.90, 0.65 - hop * 0.14, 0.07).bg(black().opacity(0.12)));
    let wiggle = (t * 3.).sin() * 0.024;
    for side in [-1., 1.] {
        let x = 0.5 + side * 0.225;
        body = body.child(patch(x, 0.84 - hop * 0.10, 0.23, 0.14, false));
        let (dx, y, w, h) = match shape {
            1 => (0.21, 0.23, 0.265, 0.265),
            2 => (0.15, 0.205, 0.16, 0.38),
            3 => (0.32, 0.46, 0.28, 0.36),
            4 => (0.11, 0.24 + side * 0.045, 0.21, 0.25),
            5 => (0.30, 0.29, 0.20, 0.29),
            6 => (0.34, 0.58, 0.29, 0.28),
            7 => (0.20, 0.26, 0.32, 0.32),
            _ => (0.0, 0.195, 0.18, 0.18),
        };
        if shape != 8 || side > 0. {
            body = body.child(fur(0.5 + side * dx + wiggle, y + side * wiggle, w, h));
        }
    }
    let height = match shape {
        2 | 6 => 0.60,
        4 | 8 => 0.71,
        _ => 0.65,
    };
    let width = if shape == 6 { 0.86 } else { 0.77 };
    let lean = look.map_or(0., |(x, _)| x.clamp(-1., 1.) * 0.025);
    body = body.child(patch(
        0.5 + lean,
        0.87 - height / 2. - breath * 0.65,
        width - breath,
        height + breath,
        true,
    ));
    let blink = t > 0. && t % 3.7 < 0.15;
    let happy = pat < 1. || hover || mood == Mood::Happy;
    let gaze = look.map_or_else(
        || (t * 0.97).sin().powi(5) * 0.062,
        |(x, _)| x.clamp(-1., 1.) * 0.066,
    );
    for side in [-1., 1.] {
        let x = 0.5 + side * 0.131 + gaze + lean;
        let y = 0.54 + look.map_or(0., |(_, y)| y.clamp(-1., 1.) * 0.045) - breath
            + match mood {
                Mood::Thinking => -0.068,
                Mood::Sad => 0.065,
                Mood::Working => 0.035,
                _ => 0.,
            };
        let ink = rgb(0x252037);
        let h = if blink {
            0.024
        } else if happy {
            0.085
        } else if mood == Mood::Alert {
            0.19
        } else {
            0.144
        };
        if happy && !blink {
            for i in -3..=3 {
                let d = i as f32 / 3.;
                body = body.child(ball(x + d * 0.047, y + 0.042 * d * d, 0.041, 0.045).bg(ink));
            }
        } else {
            body = body.child(ball(x, y, 0.078, h).bg(ink));
            if !blink {
                body = body.child(ball(x - 0.011, y - h * 0.23, 0.026, 0.033).bg(white()));
            }
        }
        if mood == Mood::Sad && !happy {
            body = body.child(ball(x - side * 0.023, y - 0.11, 0.085, 0.027).bg(ink));
        }
        body = body.child(
            ball(0.5 + side * 0.24 + gaze + lean, y + 0.078, 0.093, 0.047)
                .bg(Hsla::from(rgb(0xffb4cc)).opacity(0.58)),
        );
    }
    body
}
