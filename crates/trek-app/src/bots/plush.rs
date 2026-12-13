//! Small, independently ticking portraits. Coordinates are fractions of the portrait.
use super::scene::{self, Character, Frame};
use super::*;
use std::time::{Duration, Instant};

pub(super) const BUTTER: u32 = 0xffbc32;
pub(super) const COLORS: [(&str, u32, u32); 8] = [
    ("Iris", 0xdbcaff, 0x8967dc),
    ("Mint", 0xb5f7de, 0x35ae95),
    ("Rose", 0xffcce3, 0xe5669a),
    ("Sky", 0xbcecff, 0x509ade),
    ("Pear", 0xe8f7ae, 0x91b951),
    ("Butter", 0xfff8ae, BUTTER),
    ("Lagoon", 0xa6f5f8, 0x36aabc),
    ("Lilac", 0xf4ceff, 0xb076d4),
];

pub(super) fn tint(bot: &Bot, fallback: Hsla) -> Hsla {
    match bot.avatar() {
        Avatar::Pal(n) => rgb(COLORS[Avatar::palette(n) as usize].2).into(),
        _ => fallback,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Mood {
    #[default]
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
    character: Character,
    size: f32,
    mood: Mood,
}
struct Live {
    character: Character,
    size: f32,
    mood: Mood,
    change: Option<Instant>,
    pat: Option<Instant>,
    hover: bool,
    pending: std::rc::Rc<std::cell::Cell<bool>>,
    _visibility: Subscription,
}
impl RenderOnce for Portrait {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = SharedString::from(format!("portrait-{}-{}", self.character.key(), self.size));
        let view = window.use_keyed_state(key, cx, move |window, cx: &mut Context<Live>| Live {
            _visibility: {
                let view = cx.weak_entity();
                window.observe_window_visibility(move |_, _, cx| {
                    let _ = view.update(cx, |_, cx| cx.notify());
                })
            },
            character: self.character,
            size: self.size,
            mood: self.mood,
            change: None,
            pat: None,
            hover: false,
            pending: Default::default(),
        });
        if view.read(cx).mood != self.mood {
            view.update(cx, |v, cx| {
                v.mood = self.mood;
                v.change = Some(Instant::now());
                cx.notify();
            });
        }
        view
    }
}

impl Render for Live {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let moving = window.is_visible() && crate::motion::enabled(cx);
        let (character, s, mood, hover) = (self.character, self.size, self.mood, self.hover);
        let pat = self.pat;
        let change = self.change;
        let view = cx.weak_entity();
        let pending = self.pending.clone();
        div()
            .id("plush")
            .size(px(s))
            .flex_none()
            .on_hover(cx.listener(|v, on: &bool, _, cx| {
                v.hover = *on;
                cx.notify()
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, _, _, cx| {
                    v.pat = Some(Instant::now());
                    cx.notify();
                }),
            )
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, cx| {
                        // A clipped portrait has no animation loop. Painting after a scroll
                        // schedules its first visible tick, even when its view was retained.
                        if !window.content_mask().bounds.intersects(&bounds) {
                            return;
                        }
                        if !moving {
                            scene::pose(
                                character,
                                Frame {
                                    mood,
                                    hover,
                                    ..Default::default()
                                },
                            )
                            .paint(bounds, window);
                            return;
                        }
                        static CLOCK: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
                        let now = CLOCK.get_or_init(Instant::now).elapsed();
                        let time = now.as_secs_f32() + character.n as f32 * 0.73;
                        let delta = window.mouse_position() - bounds.center();
                        let (x, y) = (f32::from(delta.x) / s, f32::from(delta.y) / s);
                        let near = x.abs() < 3. && y.abs() < 3.;
                        let look = if near {
                            (x.clamp(-1., 1.), y.clamp(-1., 1.))
                        } else {
                            ((time * 0.98).sin().powi(5) * 0.8, 0.)
                        };
                        let asleep = !near && !hover && mood == Mood::Idle && time % 17. > 13.;
                        let pulse = |at: Option<Instant>, duration: f32| {
                            let t = at.map_or(1., |v| v.elapsed().as_secs_f32() / duration);
                            if t >= 1. {
                                0.
                            } else {
                                (t * std::f32::consts::TAU).sin().abs() * (1. - 0.65 * t)
                            }
                        };
                        let pat = pulse(pat, 0.88);
                        let arrive = match mood {
                            Mood::Happy => pulse(change, 1.16),
                            Mood::Working | Mood::Thinking => pulse(change, 0.66),
                            Mood::Alert => pulse(change, 0.9),
                            _ => 0.,
                        };
                        scene::pose(
                            character,
                            Frame {
                                mood,
                                time,
                                hover,
                                pat,
                                arrive,
                                look,
                                asleep,
                            },
                        )
                        .paint(bounds, window);
                        if pending.replace(true) {
                            return;
                        }
                        let period = if pat > 0. || arrive > 0. || hover {
                            40
                        } else if near {
                            80
                        } else if matches!(mood, Mood::Thinking | Mood::Working | Mood::Alert) {
                            160
                        } else if asleep {
                            480
                        } else {
                            240
                        };
                        let delay = period - now.as_millis() as u64 % period;
                        cx.spawn(async move |cx| {
                            cx.background_executor()
                                .timer(Duration::from_millis(delay))
                                .await;
                            pending.set(false);
                            let _ = view.update(cx, |_, cx| cx.notify());
                        })
                        .detach();
                    },
                )
                .size_full(),
            )
    }
}

pub(super) fn portrait(a: &Avatar, features: Features, size: f32, mood: Mood) -> AnyElement {
    match a {
        Avatar::Pal(n) => Portrait {
            character: Character { n: *n, features },
            size,
            mood,
        }
        .into_any_element(),
        Avatar::Image(_) => avatar_of(a, features, size),
    }
}

pub(super) fn still(n: u8, features: Features, s: f32) -> AnyElement {
    canvas(
        |_, _, _| {},
        move |b, _, window, _| {
            scene::pose(Character { n, features }, Frame::default()).paint(b, window)
        },
    )
    .size(px(s))
    .flex_none()
    .into_any_element()
}
