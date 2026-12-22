//! A bot's portrait: its picture for what it's doing, kept alive with small moves. It breathes,
//! blinks and glances at times of its own, looks toward a pointer nearby, settles softly into a
//! new pose, hops when it's happy, leans as it waves and drops off when nobody has been by.
//! Nothing here runs with motion off, in a hidden window or scrolled out of sight.
use super::cast::{self, BREATH, Character, Cut, FEET, LEAN, MARGIN, Pose};
use super::*;
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

pub(super) fn tint(bot: &Bot, fallback: Hsla) -> Hsla {
    match bot.avatar() {
        Avatar::Pal(n) => rgb(Character::of(n).who().tint).into(),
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
    /// Paused by the user.
    Resting,
}

pub(super) fn mood(bot: &Bot, status: Status, ws: &Workspace) -> Mood {
    if let Some(t) = &bot.trek {
        let mut groups = ws.bot_group_threads(&bot.id);
        groups.extend(ws.bot_staff_threads(&bot.id));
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
        Status::Paused => Mood::Resting,
        _ => Mood::Idle,
    }
}

const PAT: f32 = 1.7;
const DELIVERY: f32 = 2.8;
const JOY: f32 = 3.2;
/// How long a wave lasts; it waves again every `wave_every`.
const WAVE: f32 = 2.4;
/// Portraits move on a shared beat, so ten of them make one new frame and not ten. Standing about
/// needs few: a breath moves a small portrait less than half a pixel in one.
const CALM: f32 = 0.4;
const BUSY: f32 = 0.2;
const QUICK: f32 = 1. / 30.;
/// A pointer holds a bot's eye this long after it last moved.
const ATTENTION: f32 = 4.;

/// What a portrait knows, with times in seconds since each thing happened.
#[derive(Clone, Copy, Debug)]
struct Cue {
    mood: Mood,
    mood_age: f32,
    pat: Option<f32>,
    news: Option<f32>,
    /// Since anything last happened to it.
    quiet: f32,
    /// A pointer nearby: how far to the side, in portraits (left is negative).
    pointer: Option<f32>,
    /// The portrait is large, where a small move is easier to see.
    large: bool,
    /// One of a row that stands together (the empty page): it glances less often and for longer.
    calm: bool,
}

/// How it looks at one moment.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Look {
    pose: Pose,
    breath: i8,
    lean: i8,
    /// Off the floor, as a share of its size.
    lift: f32,
}

impl Look {
    fn at_rest(pose: Pose) -> Self {
        Look {
            pose,
            breath: 0,
            lean: 0,
            lift: 0.,
        }
    }
}

/// A fixed, scrambled number for `a` and `b`: times that look random and are the same on every
/// draw.
fn scramble(a: u32, b: u32) -> u32 {
    let mut h = a.wrapping_mul(0x9e37_79b1) ^ b.wrapping_mul(0x85eb_ca77) ^ 0x5bd1_e995;
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
    h ^ (h >> 15)
}

/// Idle eyes at `t`, and how long until they change: a blink in every few seconds (now and then
/// two), and some glances to a side. `calm`: the glances are rarer and held longer.
fn eyes(t: f32, seed: u32, calm: bool) -> (Pose, f32) {
    const STRETCH: f32 = 16. * CALM;
    const SHUT: f32 = 0.13;
    let slot = (t / STRETCH).floor();
    let at = t - slot * STRETCH;
    let h = scramble(slot as u32, seed);
    // Each starts on a beat, where a breath draws the portrait anyway.
    let beats = |bits: u32, n: u32| (h >> bits & 0xff) % n;
    // In beats: how many of four stretches have a glance, and how long it holds.
    let (often, hold) = if calm {
        (0, 4 + beats(16, 3))
    } else {
        (1, 1 + beats(16, 3))
    };
    let glance = h >> 26 & 3 <= often;
    let blink = if calm {
        // In a row standing calm the blinks are all there is to see. On the beat, and early in
        // the stretch, two or three of the row would shut their eyes in the same frame: so each
        // falls somewhere inside its beat, anywhere in a stretch with no glance to leave room for.
        let within = (scramble(h, 5) & 0xff) as f32 / 256. * 0.9;
        (beats(0, if glance { 7 } else { 15 }) as f32 + within) * CALM
    } else {
        beats(0, 10) as f32 * CALM
    };
    let mut script = vec![(blink, blink + SHUT, Pose::Blink)];
    if h >> 24 & 3 == 0 {
        script.push((blink + 0.29, blink + 0.29 + SHUT, Pose::Blink));
    }
    if glance {
        let side = if h >> 28 & 1 == 0 {
            Pose::Left
        } else {
            Pose::Right
        };
        let from = blink + (2 + beats(8, 2)) as f32 * CALM;
        let to = from + hold as f32 * CALM;
        script.push((from, to, side));
    }
    for (from, to, pose) in script {
        if at < from {
            return (Pose::Open, from - at);
        }
        if at < to {
            return (pose, to - at);
        }
    }
    (Pose::Open, STRETCH - at)
}

/// When a portrait is worth looking at again.
#[derive(Clone, Copy, Debug)]
struct Next {
    beat: f32,
    /// Something happens between beats, this many seconds away.
    within: f32,
}

impl Next {
    fn wait(self, t: f32) -> f32 {
        // Just past the beat, never just before it.
        (self.beat - t % self.beat).min(self.within) + 0.002
    }
}

/// What it does now (`t`: the clock every portrait shares), and when to look again.
fn act(c: &Cue, t: f32, seed: u32) -> (Look, Next) {
    use std::f32::consts::TAU;
    let own = scramble(seed, 7) as f32 / u32::MAX as f32;
    let joy = c.mood == Mood::Happy && c.mood_age < JOY;
    let drowsy = 90. + own * 60.;
    let mut next = Next {
        beat: if c.large { BUSY } else { CALM },
        within: f32::INFINITY,
    };
    let pose = if c.pat.is_some_and(|age| age < PAT) {
        Pose::Patted
    } else if c.news.is_some_and(|age| age < DELIVERY) && !joy && c.mood != Mood::Sad {
        Pose::Delivering
    } else {
        match c.mood {
            Mood::Thinking => Pose::Thinking,
            Mood::Working => Pose::Busy,
            Mood::Alert => Pose::NeedsYou,
            Mood::Sad => Pose::Sad,
            Mood::Happy if joy => Pose::Happy,
            Mood::Resting if c.pointer.is_none() => Pose::Asleep,
            _ if c.pointer.is_none() && c.quiet > drowsy => Pose::Asleep,
            _ => {
                let (own, until) = eyes(t, seed, c.calm);
                next.within = until;
                match c.pointer {
                    _ if own == Pose::Blink => own,
                    Some(x) if x < -0.55 => Pose::Left,
                    Some(x) if x > 0.55 => Pose::Right,
                    Some(_) => Pose::Open,
                    None => own,
                }
            }
        }
    };
    if c.pointer.is_some() {
        next.beat = QUICK * 3.;
    }
    // Breath: about 1%, slower and deeper asleep, quicker at work.
    let (rate, depth) = match pose {
        Pose::Asleep => (1.3, 0.015),
        Pose::Busy => (3.6, 0.012),
        _ => (1.9, 0.012),
    };
    if pose == Pose::Busy {
        next.beat = next.beat.min(BUSY);
    }
    let mut look = Look::at_rest(pose);
    look.breath = ((t * rate + own * TAU).sin() * depth / BREATH).round() as i8;
    match pose {
        Pose::Happy => {
            look.lift = (c.mood_age * 6.5).sin().abs() * 0.05 * (-1.2 * c.mood_age).exp();
            next.beat = QUICK;
            if look.lift < 0.002 {
                look.lift = 0.;
            }
        }
        Pose::NeedsYou => {
            let every = 16. + own * 8.;
            let at = c.mood_age % every;
            if at < WAVE {
                let lean = 0.052 * (at * 7.).sin() * (-0.6 * at).exp();
                look.lean = (lean / LEAN).round() as i8;
                next.beat = QUICK;
            } else {
                next.within = every - at;
            }
        }
        _ => {}
    }
    (look, next)
}

/// How much taller it is `age` seconds into a new pose: it drops into it and settles.
fn settle(age: f32) -> f32 {
    if age > 0.7 {
        return 1.;
    }
    1. - 0.13 * (-7. * age).exp() * (19. * age).cos()
}

#[derive(IntoElement)]
struct Portrait {
    character: Character,
    size: f32,
    /// It takes its box's shape, which moves by itself (the empty page's row).
    fill: bool,
    mood: Mood,
    unread: usize,
}

struct Live {
    character: Character,
    size: f32,
    fill: bool,
    mood: Mood,
    mood_since: Instant,
    unread: usize,
    news: Option<Instant>,
    pat: Option<Instant>,
    stirred: Instant,
    pointer: Point<Pixels>,
    pointed: Option<Instant>,
    /// The pose it's in, and when it took it (none: as it was first drawn).
    pose: Option<(Pose, Option<Instant>)>,
    shown: Look,
    /// Where it was last drawn.
    place: Rc<Cell<Bounds<Pixels>>>,
    /// Something is already waiting to look again.
    waiting: Rc<Cell<bool>>,
    _visibility: Subscription,
}

impl RenderOnce for Portrait {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = SharedString::from(format!("portrait-{}-{}", self.character.seed(), self.size));
        let view = window.use_keyed_state(key, cx, |window, cx: &mut Context<Live>| {
            let now = Instant::now();
            let view = cx.weak_entity();
            Live {
                _visibility: window.observe_window_visibility(move |_, _, cx| {
                    let _ = view.update(cx, |_, cx| cx.notify());
                }),
                character: self.character,
                size: self.size,
                fill: self.fill,
                mood: self.mood,
                mood_since: now,
                unread: self.unread,
                news: None,
                pat: None,
                stirred: now,
                pointer: window.mouse_position(),
                pointed: None,
                pose: None,
                shown: Look::at_rest(Pose::Open),
                place: Default::default(),
                waiting: Default::default(),
            }
        });
        let live = view.read(cx);
        if live.mood != self.mood || live.unread != self.unread {
            view.update(cx, |v, cx| {
                let now = Instant::now();
                if v.mood != self.mood {
                    v.mood = self.mood;
                    v.mood_since = now;
                }
                if self.unread > v.unread {
                    v.news = Some(now);
                }
                v.unread = self.unread;
                v.stirred = now;
                cx.notify();
            });
        }
        view
    }
}

/// The clock every portrait shares, so their moves land on the same frames.
/// It starts over every couple of hours, at a beat, while an `f32` still tells milliseconds apart.
fn clock_secs() -> f32 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    (START.get_or_init(Instant::now).elapsed().as_secs_f64() % 6400.) as f32
}

impl Live {
    /// How it looks now, how tall it is, and how long to wait before looking again.
    fn now(&mut self, window: &Window) -> (Look, f32, f32) {
        let now = Instant::now();
        let since = |at: Instant| (now - at).as_secs_f32();
        let mouse = window.mouse_position();
        if mouse != self.pointer {
            self.pointer = mouse;
            self.pointed = Some(now);
        }
        let place = self.place.get();
        let away = mouse - place.center();
        let (x, y) = (f32::from(away.x) / self.size, f32::from(away.y) / self.size);
        let pointer = (self.pointed.is_some_and(|at| since(at) < ATTENTION)
            && place.size.width > px(0.)
            && x.abs() < 3.
            && y.abs() < 3.)
            .then_some(x);
        if pointer.is_some() {
            self.stirred = now;
        }
        let cue = Cue {
            mood: self.mood,
            mood_age: since(self.mood_since),
            pat: self.pat.map(since),
            news: self.news.map(since),
            quiet: since(self.stirred),
            pointer,
            large: self.size > 60.,
            calm: self.fill,
        };
        let t = clock_secs();
        let (mut look, mut next) = act(&cue, t, self.character.seed());
        if self.fill {
            // Its box does the moving.
            look = Look::at_rest(look.pose);
        }
        // The eyes are part of standing there: a blink isn't a new pose.
        let stance = if look.pose.eyes_only() {
            Pose::Open
        } else {
            look.pose
        };
        match self.pose {
            Some((p, _)) if p == stance => {}
            Some(_) => self.pose = Some((stance, Some(now))),
            None => self.pose = Some((stance, None)),
        }
        let mut tall = 1.;
        if let Some((_, Some(at))) = self.pose
            && !self.fill
        {
            tall = settle(since(at));
            if tall != 1. {
                next.beat = QUICK;
            }
        }
        (look, tall, next.wait(t))
    }
}

/// Draws `look` with its feet on the floor of `bounds`, `tall` times its height.
fn paint(
    character: Character,
    size: f32,
    look: Look,
    tall: f32,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let cut = Cut {
        character,
        pose: look.pose,
        side: (size * window.scale_factor()).round().max(1.) as u32,
        breath: look.breath,
        lean: look.lean,
    };
    let Some(image) = cast::texture(cut, window, cx) else {
        return;
    };
    // The margin is whole pixels, so a portrait at rest is drawn pixel for pixel.
    let margin = (cut.side as f32 * MARGIN).round() / cut.side as f32;
    let (w, h) = (bounds.size.width, bounds.size.height);
    let wide = 1. / tall.sqrt();
    let full = 1. + 2. * margin;
    let place = Bounds::new(
        bounds.origin
            + point(
                w * (0.5 - 0.5 * full * wide),
                h * (FEET - (FEET + margin) * tall - look.lift),
            ),
        gpui_kit::size(w * full * wide, h * full * tall),
    );
    let _ = window.paint_image(place, place, Default::default(), image, 0, false);
}

impl Render for Live {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let moving = window.is_visible() && crate::motion::enabled(cx);
        let (look, tall, next) = if moving {
            self.now(window)
        } else {
            (
                Look::at_rest(match self.mood {
                    Mood::Idle => Pose::Open,
                    Mood::Thinking => Pose::Thinking,
                    Mood::Working => Pose::Busy,
                    Mood::Alert => Pose::NeedsYou,
                    Mood::Happy => Pose::Happy,
                    Mood::Sad => Pose::Sad,
                    Mood::Resting => Pose::Asleep,
                }),
                1.,
                0.,
            )
        };
        self.shown = look;
        let (character, size, fill) = (self.character, self.size, self.fill);
        let (place, waiting) = (self.place.clone(), self.waiting.clone());
        let view = cx.weak_entity();
        let outer = div().id("bot-portrait").test_support().flex_none();
        let outer = if self.fill {
            outer.size_full()
        } else {
            outer.size(px(size))
        };
        outer
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, _, _, cx| {
                    let now = Instant::now();
                    (v.pat, v.stirred) = (Some(now), now);
                    cx.notify();
                }),
            )
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, cx| {
                        place.set(bounds);
                        // Out of sight it stops; the draw that scrolls it back starts it again.
                        if !window.content_mask().bounds.intersects(&bounds) {
                            return;
                        }
                        // A box smaller than its full size (a narrow window) gets a smaller cut, in
                        // steps, so a squash on landing doesn't make a new one each frame.
                        let size = if fill {
                            let (w, h) = (bounds.size.width, bounds.size.height);
                            let share = (w.as_f32() * h.as_f32()).sqrt() / size;
                            size * ((share * 4.).ceil() / 4.).clamp(0.25, 1.)
                        } else {
                            size
                        };
                        paint(character, size, look, tall, bounds, window, cx);
                        if moving && !waiting.replace(true) {
                            look_again(view, waiting, next, window, cx);
                        }
                    },
                )
                .size_full(),
            )
    }
}

/// Waits and looks again, drawing only when something has changed.
fn look_again(
    view: WeakEntity<Live>,
    waiting: Rc<Cell<bool>>,
    next: f32,
    window: &Window,
    cx: &App,
) {
    window
        .spawn(cx, async move |cx| {
            let mut next = next;
            loop {
                cx.background_executor()
                    .timer(Duration::from_secs_f32(next))
                    .await;
                let again = view.update_in(cx, |v, window, cx| {
                    let shown = v.shown;
                    let (look, tall, next) = v.now(window);
                    if look != shown || tall != 1. || !window.is_visible() {
                        cx.notify();
                        return None;
                    }
                    Some(next)
                });
                match again {
                    Ok(Some(n)) => next = n,
                    _ => break,
                }
            }
            waiting.set(false);
        })
        .detach();
}

/// A bot's portrait, alive. `unread` is how much is new from it: when it grows, the bot brings
/// a letter.
pub(super) fn portrait(a: &Avatar, size: f32, mood: Mood, unread: usize) -> AnyElement {
    match a {
        Avatar::Pal(n) => Portrait {
            character: Character::of(*n),
            size,
            fill: false,
            mood,
            unread,
        }
        .into_any_element(),
        Avatar::Image(_) => avatar_of(a, size),
    }
}

/// Character `n` in a box that moves by itself.
pub(super) fn in_box(n: u8, size: f32) -> AnyElement {
    Portrait {
        character: Character::of(n),
        size,
        fill: true,
        mood: Mood::Idle,
        unread: 0,
    }
    .into_any_element()
}

/// A character standing still, for the small ones beside words.
pub(super) fn still(n: u8, size: f32) -> AnyElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, cx| {
            let look = Look::at_rest(Pose::Open);
            paint(Character::of(n), size, look, 1., bounds, window, cx)
        },
    )
    .size(px(size))
    .flex_none()
    .into_any_element()
}

#[cfg(test)]
mod tests {
    // By name: `gpui_kit::*` has a `test` of its own.
    use super::{BREATH, Cue, DELIVERY, JOY, LEAN, Mood, Pose, act, eyes, settle};

    const CUE: Cue = Cue {
        mood: Mood::Idle,
        mood_age: 100.,
        pat: None,
        news: None,
        quiet: 10.,
        pointer: None,
        large: false,
        calm: false,
    };

    fn pose(cue: Cue) -> Pose {
        // Between blinks.
        (0..100)
            .map(|i| act(&cue, 200. + i as f32 * 0.05, 3).0.pose)
            .find(|p| *p != Pose::Blink)
            .unwrap()
    }

    #[test]
    fn each_state_has_its_pose() {
        for (mood, want) in [
            (Mood::Thinking, Pose::Thinking),
            (Mood::Working, Pose::Busy),
            (Mood::Alert, Pose::NeedsYou),
            (Mood::Sad, Pose::Sad),
            (Mood::Resting, Pose::Asleep),
        ] {
            assert_eq!(pose(Cue { mood, ..CUE }), want);
        }
        let happy = Cue {
            mood: Mood::Happy,
            mood_age: 1.,
            ..CUE
        };
        assert_eq!(pose(happy), Pose::Happy);
        // And then it's itself again.
        assert_ne!(
            pose(Cue {
                mood_age: JOY + 1.,
                ..happy
            }),
            Pose::Happy
        );
    }

    #[test]
    fn a_pat_comes_before_a_letter_and_a_letter_before_the_rest() {
        let news = Cue {
            mood: Mood::Alert,
            news: Some(0.5),
            ..CUE
        };
        assert_eq!(pose(news), Pose::Delivering);
        assert_eq!(
            pose(Cue {
                pat: Some(0.5),
                ..news
            }),
            Pose::Patted
        );
        assert_eq!(
            pose(Cue {
                news: Some(DELIVERY + 0.1),
                ..news
            }),
            Pose::NeedsYou
        );
        // Finishing a task is joy first.
        assert_eq!(
            pose(Cue {
                mood: Mood::Happy,
                mood_age: 0.5,
                ..news
            }),
            Pose::Happy
        );
    }

    #[test]
    fn it_looks_toward_a_pointer_and_sleeps_when_nobody_comes() {
        let at = |x| {
            pose(Cue {
                pointer: Some(x),
                ..CUE
            })
        };
        assert_eq!(
            (at(-2.), at(0.), at(2.)),
            (Pose::Left, Pose::Open, Pose::Right)
        );
        let long = Cue { quiet: 200., ..CUE };
        assert_eq!(pose(long), Pose::Asleep);
        assert_eq!(
            pose(Cue {
                pointer: Some(0.),
                ..long
            }),
            Pose::Open
        );
        // A bot at work or waiting never dozes off.
        assert_eq!(
            pose(Cue {
                mood: Mood::Alert,
                ..long
            }),
            Pose::NeedsYou
        );
    }

    #[test]
    fn blinks_are_short_and_come_at_uneven_times() {
        for seed in 0..16 {
            let (mut t, mut blinks, mut glances) = (0., vec![], 0);
            while t < 300. {
                let (pose, until) = eyes(t, seed, false);
                assert!(until > 0. && until <= 6.4, "{t} {until}");
                match pose {
                    Pose::Blink => {
                        assert!(until < 0.14);
                        blinks.push(t);
                    }
                    Pose::Left | Pose::Right => glances += 1,
                    _ => {}
                }
                t += until + 0.001;
            }
            assert!((40..=75).contains(&blinks.len()), "{}", blinks.len());
            assert!((10..=40).contains(&glances), "{glances}");
            let gaps: Vec<i32> = blinks
                .windows(2)
                .map(|w| ((w[1] - w[0]) * 10.) as i32)
                .collect();
            assert!(gaps.iter().collect::<std::collections::HashSet<_>>().len() > 10);
        }
    }

    #[test]
    fn a_row_standing_together_glances_seldom_and_holds_it() {
        for seed in 0..16 {
            let (mut t, mut glances, mut blinks) = (0., 0, 0);
            while t < 600. {
                let (pose, until) = eyes(t, seed, true);
                assert!(until > 0. && until <= 6.4, "{t} {until}");
                match pose {
                    Pose::Left | Pose::Right => {
                        // From where it starts: `until` is what's left of it.
                        assert!(until > 1.5 && until < 2.5, "{until}");
                        glances += 1;
                    }
                    Pose::Blink => blinks += 1,
                    _ => {}
                }
                t += until + 0.001;
            }
            // About one stretch in four, where a row by itself has one in two.
            assert!((8..=40).contains(&glances), "{glances}");
            assert!(blinks > 80, "{blinks}");
        }
    }

    #[test]
    fn a_row_standing_together_does_not_blink_in_step() {
        // When each of a row of eight next shuts its eyes, stretch by stretch.
        let (mut together, mut pairs) = (0, 0);
        for slot in 0..400 {
            let from = slot as f32 * 6.4;
            let starts: Vec<f32> = (1..=8)
                .map(|seed| {
                    let (pose, until) = eyes(from + 0.01, seed, true);
                    if pose == Pose::Blink { 0. } else { until }
                })
                .collect();
            for (i, a) in starts.iter().enumerate() {
                for b in &starts[i + 1..] {
                    pairs += 1;
                    together += usize::from((a - b).abs() < 1. / 60.);
                }
            }
        }
        // On the beat it was one pair in seven.
        assert!(together * 100 < pairs, "{together} of {pairs}");
    }

    #[test]
    fn the_moves_are_small_and_end_at_rest() {
        for i in 0..2000 {
            let t = i as f32 * 0.037;
            for mood in [Mood::Idle, Mood::Working, Mood::Alert, Mood::Happy] {
                let cue = Cue {
                    mood,
                    mood_age: t,
                    quiet: t,
                    ..CUE
                };
                let (look, next) = act(&cue, t, i % 16);
                assert!((look.breath as f32 * BREATH).abs() < 0.02);
                assert!((look.lean as f32 * LEAN).abs() < 0.06);
                assert!((0. ..0.06).contains(&look.lift));
                let wait = next.wait(t);
                assert!(wait > 0. && wait < 0.41, "{wait}");
            }
        }
        assert!((0.86..0.88).contains(&settle(0.)));
        assert_eq!(settle(0.8), 1.);
    }
}
