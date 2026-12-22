//! The row of characters on the empty Bots page, each its one picture moved as a soft puppet
//! (`trek_puppet`): they breathe, look after the pointer each in its own way, and the one the
//! pointer comes to hops. Nothing here runs with motion off, in a window that is hidden or not in
//! front, or scrolled out of sight.
//!
//! So far only the fox and the kitten have a rig, and they stand in for the other six.
use super::cast::{self, Character};
use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::*;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};
use trek_puppet::{
    Actor, Attention, Eyes, FOX, FOX_TEMPER, KITTEN, KITTEN_TEMPER, Order, Place, Pose, Puppet,
    Rig, Temper,
};

/// Who stands where, and how big in points: the two in the middle the biggest and the rest
/// stepping down to the sides.
pub(super) const ROW: [(u8, f32); 8] = [
    (2, 62.),
    (7, 72.),
    (8, 82.),
    (1, 102.),
    (3, 102.),
    (4, 82.),
    (6, 72.),
    (5, 62.),
];
/// Between two of them, and under their floor, in points.
const GAP: f32 = 8.;
const UNDER: f32 = 14.;

/// The row's full width.
pub(super) fn across() -> f32 {
    ROW.iter().map(|(_, size)| size).sum::<f32>() + GAP * (ROW.len() - 1) as f32
}

/// How the row is paced.
struct Pace {
    /// The puppets stand on the page at all.
    on: bool,
    /// How often a second it looks whether anyone needs drawing, while nothing moves fast.
    rest: f32,
    /// How much heads and weight wander while standing (`Actor::drift`).
    drift: f32,
    /// Counted as in front whatever the window says.
    front: Option<bool>,
    /// Seconds from one glance to the next, about. 0: nobody glances.
    glance: f32,
    /// How far, in pixels, a character may be from its picture before it gets a new one. 0: a
    /// new one by the clock instead, every frame while it acts and at `rest` while it doesn't.
    fine: f32,
}

/// In a shots build `TREK_BOTS_SCENE` changes the pace for a measurement, words with commas
/// between: `off` (the page as it was), `rest=15`, `drift=0`, `glance=0`, `fine=0`, `front=0`
/// (as if another window were in front).
fn pace() -> &'static Pace {
    static PACE: std::sync::LazyLock<Pace> = std::sync::LazyLock::new(|| {
        let mut pace = Pace {
            on: true,
            rest: 30.,
            drift: 1.,
            front: None,
            glance: 4.5,
            fine: 0.1,
        };
        if cfg!(feature = "shots") {
            let words = std::env::var("TREK_BOTS_SCENE").unwrap_or_default();
            for word in words.split(',') {
                let (name, value) = word.split_once('=').unwrap_or((word, ""));
                let number = value.trim().parse::<f32>().ok();
                match (name.trim(), number) {
                    ("off", _) => pace.on = false,
                    ("rest", Some(n)) => pace.rest = n.clamp(1., 60.),
                    ("drift", Some(n)) => pace.drift = n.clamp(0., 1.),
                    ("front", Some(n)) => pace.front = Some(n != 0.),
                    ("glance", Some(n)) => pace.glance = n.max(0.),
                    ("fine", Some(n)) => pace.fine = n.max(0.),
                    _ => {}
                }
            }
        }
        pace
    });
    &PACE
}

/// The puppets stand on the page.
pub(super) fn on() -> bool {
    pace().on
}

/// The row, alive.
#[derive(IntoElement)]
pub(super) struct Lineup;

impl RenderOnce for Lineup {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        window.use_keyed_state("bots-scene", cx, |window, cx| Scene::new(window, cx))
    }
}

/// One of the row.
struct Member {
    character: Character,
    rig: &'static Rig,
    temper: Temper,
    /// Its side in points when the row has all its width.
    points: f32,
    seed: u32,
    body: Option<Body>,
}

/// A member made for one size.
struct Body {
    puppet: Puppet,
    actor: Actor,
    side: u32,
    /// What is on screen: the pose it was drawn in (none: the picture, unmoved).
    image: Option<(Option<Pose>, Arc<RenderImage>)>,
    /// When all of that was drawn.
    drawn: Instant,
}

/// What it takes to show a character as it is now.
enum Redo {
    Nothing,
    Eyes,
    All,
}

struct Scene {
    cast: Vec<Member>,
    /// When it last moved on. None: it wasn't moving.
    stepped: Option<Instant>,
    /// Where the pointer was, and when it last moved.
    pointer: (Point<Pixels>, Instant),
    /// Which of them the pointer is on.
    over: Option<usize>,
    /// A frame is already asked for.
    waiting: Rc<Cell<bool>>,
    /// Who is glancing, where to and until when; and when the next glance is due.
    glance: Option<(usize, (f32, f32), Instant)>,
    next_glance: Instant,
    dice: u64,
    tally: Tally,
    _watch: [Subscription; 3],
}

/// What the row cost, told in the log every ten seconds of a shots build.
#[derive(Default)]
struct Tally {
    since: Option<Instant>,
    frames: u32,
    pictures: u32,
    eyes: u32,
    bytes: usize,
    spent: Duration,
    sent: Duration,
}

impl Tally {
    fn tell(&mut self, now: Instant) {
        let since = *self.since.get_or_insert(now);
        let over = (now - since).as_secs_f32();
        if over < 10. {
            return;
        }
        if cfg!(feature = "shots") {
            tracing::info!(
                "bots scene: {:.1} frames a second, {:.1} whole pictures and {:.1} of eyes alone, {:.2} MB a second; drawing them {:.2}% of a core, handing them over {:.2}%",
                self.frames as f32 / over,
                self.pictures as f32 / over,
                self.eyes as f32 / over,
                self.bytes as f32 / over / 1048576.,
                self.spent.as_secs_f32() / over * 100.,
                self.sent.as_secs_f32() / over * 100.,
            );
        }
        *self = Tally {
            since: Some(now),
            ..Tally::default()
        };
    }
}

impl Scene {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let cast = ROW
            .into_iter()
            .enumerate()
            .map(|(i, (_, points))| {
                let (n, rig, temper) = if i % 2 == 0 {
                    (8, &FOX, FOX_TEMPER)
                } else {
                    (1, &KITTEN, KITTEN_TEMPER)
                };
                Member {
                    character: Character::of(n),
                    rig,
                    temper,
                    points,
                    seed: i as u32 + 1,
                    body: None,
                }
            })
            .collect();
        let now = Instant::now();
        let view = cx.weak_entity();
        Scene {
            cast,
            stepped: None,
            // A pointer that was already there when the page opened isn't one that came.
            pointer: (
                window.mouse_position(),
                now.checked_sub(Duration::from_secs(60)).unwrap_or(now),
            ),
            over: None,
            waiting: Default::default(),
            glance: None,
            next_glance: now + Duration::from_secs(3),
            dice: 0x9e37_79b9_7f4a_7c15,
            tally: Tally::default(),
            _watch: [
                window.observe_window_visibility(move |_, _, cx| {
                    let _ = view.update(cx, |_, cx| cx.notify());
                }),
                cx.observe_window_activation(window, |_, _, cx| cx.notify()),
                // Its pictures leave the window's atlas with it.
                cx.on_release_in(window, |scene, window, cx| {
                    for member in &mut scene.cast {
                        if let Some((_, image)) = member.body.take().and_then(|body| body.image) {
                            cx.drop_image(image, Some(window));
                        }
                    }
                }),
            ],
        }
    }

    /// Moves everyone on and draws them over `row`, the row's box with the room under its floor.
    fn paint(&mut self, row: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        // Out of sight it stops; the draw that scrolls it back starts it again.
        if !window.content_mask().bounds.intersects(&row) {
            self.stepped = None;
            return;
        }
        let pace = pace();
        let motion = crate::motion::enabled(cx);
        let front = pace
            .front
            .unwrap_or_else(|| window.is_window_active() || crate::mascot::force_active());
        let moving = motion && front && window.is_visible();
        let now = Instant::now();
        let dt = match self.stepped {
            Some(at) if moving => (now - at).as_secs_f32(),
            _ => 0.,
        };
        self.stepped = moving.then_some(now);

        let mouse = window.mouse_position();
        if mouse != self.pointer.0 {
            self.pointer = (mouse, now);
        }
        // They look after a pointer that moves, and home again once it has rested.
        let pointer = (moving && now - self.pointer.1 < Duration::from_millis(2500))
            .then(|| (mouse.x.as_f32(), mouse.y.as_f32()));

        // Where each stands: the row's own layout, by shares of its width.
        let scale = window.scale_factor();
        let unit = row.size.width.as_f32() / across();
        let floor = row.origin.y.as_f32() + row.size.height.as_f32() - UNDER;
        let mut left = row.origin.x.as_f32();
        let boxes: Vec<(f32, f32)> = ROW
            .iter()
            .map(|(_, points)| {
                let at = (left, points * unit);
                left += (points + GAP) * unit;
                at
            })
            .collect();
        let over = boxes.iter().position(|&(x, wide)| {
            (x..x + wide).contains(&mouse.x.as_f32())
                && (floor - wide..floor).contains(&mouse.y.as_f32())
        });
        let came = (moving && over != self.over).then_some(over).flatten();
        self.over = over;

        // Until there is a director: now and then one of them looks somewhere for a moment, so a
        // page at rest is as busy as the real one will be.
        if self.glance.is_some_and(|(.., until)| now >= until) || !moving {
            self.glance = None;
        }
        if moving && pace.glance > 0. && self.glance.is_none() && now >= self.next_glance {
            let mut roll = || {
                // splitmix64
                self.dice = self.dice.wrapping_add(0x9e37_79b9_7f4a_7c15);
                let mut z = self.dice;
                z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
                z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
                ((z ^ (z >> 31)) >> 40) as f32 / (1u64 << 24) as f32
            };
            let who = (roll() * ROW.len() as f32) as usize % ROW.len();
            let side = if roll() < 0.5 { -1. } else { 1. };
            let to = (side * (0.45 + 0.5 * roll()), -0.25 + 0.5 * roll());
            let held = Duration::from_secs_f32(1.4 + 1.4 * roll());
            let rest = Duration::from_secs_f32(pace.glance * (0.6 + 0.8 * roll()));
            self.glance = Some((who, to, now + held));
            self.next_glance = now + held + rest;
        }
        let glance = self.glance;

        let dark = cx.theme().mode.is_dark();
        let from = Instant::now();
        let mut painted = vec![];
        for (i, (member, &(x, wide))) in self.cast.iter_mut().zip(&boxes).enumerate() {
            // A narrow window makes the row smaller: a smaller picture then, in steps, so
            // dragging the window's edge doesn't make a new one each frame.
            let share = ((unit * 4.).ceil() / 4.).clamp(0.25, 1.);
            let side = (member.points * share * scale).round().max(8.) as u32;
            if member.body.as_ref().is_none_or(|body| body.side != side) {
                let old = member.body.take().and_then(|body| body.image);
                if let Some((_, image)) = old {
                    cx.drop_image(image, Some(window));
                }
                member.body = Body::new(member, side, pace.drift);
            }
            let Some(body) = &mut member.body else {
                continue;
            };
            body.actor.place = Place {
                x: x + wide / 2.,
                floor,
                size: wide,
            };
            let pose = if !motion {
                None
            } else if moving {
                let (at, speed) = match (pointer, glance) {
                    (Some(_), _) => (Attention::Pointer, 1.),
                    (None, Some((who, to, _))) if who == i => (Attention::Toward(to.0, to.1), 0.8),
                    _ => (Attention::Toward(0., 0.), 1.),
                };
                body.actor.look(at, speed);
                if came == Some(i) {
                    body.actor.hop(None);
                } else if came.is_some_and(|c| c.abs_diff(i) == 1) {
                    // A neighbour feels the landing.
                    body.actor.bob(0.05, 0.66);
                }
                Some(body.actor.step(dt, pointer))
            } else {
                // Not in front: as it was last seen.
                body.image.as_ref().and_then(|(pose, _)| *pose)
            };
            let lift = pose.map_or(0., |pose| pose.lift);
            let redo = match (&body.image, &pose) {
                // A new picture when this one would look different: a breath moves a hundredth
                // of a pixel in a frame, and nobody sees it until it has added up.
                (Some((Some(drawn), _)), Some(pose)) if pace.fine > 0. => {
                    if body.puppet.apart(drawn, pose) >= pace.fine {
                        Redo::All
                    } else if drawn.eyes() != pose.eyes() {
                        Redo::Eyes
                    } else {
                        Redo::Nothing
                    }
                }
                // Or by the clock: every frame while it acts or its eyes change, and a breath
                // alone at the pace of rest.
                (Some((Some(drawn), _)), Some(pose)) => {
                    let rested = now - body.drawn >= Duration::from_secs_f32(0.9 / pace.rest);
                    let due = rested || body.actor.acting() || drawn.eyes() != pose.eyes();
                    if drawn != pose && due {
                        Redo::All
                    } else {
                        Redo::Nothing
                    }
                }
                (Some((drawn, _)), pose) if drawn == pose => Redo::Nothing,
                _ => Redo::All,
            };
            let (w, h) = body.puppet.size();
            let fresh = match (redo, &body.image, pose) {
                (Redo::Nothing, ..) => None,
                // The body as it was drawn, with the eyes it has now.
                (Redo::Eyes, Some((Some(drawn), image)), Some(pose)) => {
                    let shown = Pose {
                        gx: pose.gx,
                        gy: pose.gy,
                        lid: pose.lid,
                        lid_lo: pose.lid_lo,
                        ..*drawn
                    };
                    let mut bytes = image.as_bytes(0).unwrap_or_default().to_vec();
                    if bytes.len() == (w * h * 4) as usize {
                        body.puppet.draw_eyes(&shown, &mut bytes);
                        self.tally.eyes += 1;
                        Some((Some(shown), bytes))
                    } else {
                        None
                    }
                }
                (_, _, pose) => {
                    let mut bytes = vec![0; (w * h * 4) as usize];
                    match &pose {
                        Some(pose) => body.puppet.draw(pose, &mut bytes),
                        None => body.puppet.still(&mut bytes),
                    }
                    body.drawn = now;
                    self.tally.pictures += 1;
                    Some((pose, bytes))
                }
            };
            if let Some((shown, bytes)) = fresh {
                self.tally.bytes += bytes.len();
                let Some(picture) = image::RgbaImage::from_raw(w, h, bytes) else {
                    continue;
                };
                let image = Arc::new(RenderImage::new(vec![image::Frame::new(picture)]));
                if let Some((_, old)) = body.image.replace((shown, image)) {
                    cx.drop_image(old, Some(window));
                }
            }
            let Some((_, image)) = body.image.clone() else {
                continue;
            };
            // The picture's own pixels fall on the screen's where the row has its full size.
            let grown = wide * scale / side as f32;
            let snap = |v: f32| (v * scale).round() / scale;
            let corner = body.puppet.corner();
            let to_points = grown / scale;
            let place = Bounds::new(
                point(
                    px(snap(x) - corner.0 as f32 * to_points),
                    px(snap(floor - wide)
                        - (corner.1 as f32 + lift * body.puppet.px()) * to_points),
                ),
                size(px(w as f32 * to_points), px(h as f32 * to_points)),
            );
            // Its shadow, smaller and fainter as it leaves the floor.
            let air = body.actor.in_the_air();
            let under = 0.58 * (1. - 0.45 * air) * wide;
            let shadow = Bounds::new(
                point(px(x + (wide - under) / 2.), px(floor - 0.03 * wide - 4.)),
                size(px(under), px(4.)),
            );
            let dim = if dark { 0.55 } else { 0.16 };
            let dim = dim * (1. - 0.5 * air);
            painted.push((shadow, dim, place, image));
        }
        self.tally.spent += from.elapsed();
        self.tally.frames += 1;
        self.tally.tell(now);

        // The shadows first, so everyone stands on theirs.
        for (shadow, dim, ..) in &painted {
            window.paint_drop_shadows(
                *shadow,
                Corners::all(px(2.)),
                &[BoxShadow {
                    color: black().opacity(*dim),
                    offset: point(px(0.), px(1.)),
                    blur_radius: px(7.),
                    spread_radius: px(1.),
                    inset: false,
                }],
            );
        }
        let from = Instant::now();
        for (.., place, image) in painted {
            let _ = window.paint_image(place, place, Default::default(), image, 0, false);
        }
        self.tally.sent += from.elapsed();

        if !moving {
            return;
        }
        // Every frame of the screen while something moves fast. A breath, a blink and a held
        // look need half as many.
        let quick = self
            .cast
            .iter()
            .any(|member| member.body.as_ref().is_some_and(|body| body.actor.quick()));
        if quick {
            window.request_animation_frame();
        } else if !self.waiting.replace(true) {
            let (view, waiting) = (cx.weak_entity(), self.waiting.clone());
            let wait = Duration::from_secs_f32(1. / pace.rest);
            window
                .spawn(cx, async move |cx| {
                    cx.background_executor().timer(wait).await;
                    waiting.set(false);
                    let _ = view.update(cx, |_, cx| cx.notify());
                })
                .detach();
        }
    }
}

impl Body {
    /// None: there's no such picture.
    fn new(member: &Member, side: u32, drift: f32) -> Option<Self> {
        let picture = member.character.picture(cast::Pose::Open)?;
        let eyes = member
            .character
            .eyes()
            .and_then(|bytes| Eyes::from_bytes(&bytes).ok())
            .unwrap_or_else(Eyes::none);
        let puppet = Puppet::new(member.rig, picture.as_raw(), eyes, side, Order::Bgra);
        let mut actor = Actor::new(member.temper, &puppet, member.seed);
        actor.drift = drift;
        Some(Body {
            puppet,
            actor,
            side,
            image: None,
            drawn: Instant::now(),
        })
    }
}

impl Render for Scene {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let across = across();
        let view = cx.weak_entity();
        h_flex()
            .id("bots-lineup")
            .test_support()
            .relative()
            .w_full()
            .max_w(px(across))
            .items_end()
            .justify_between()
            .pb(px(UNDER))
            // Each one's place in the row, for the layout and for what points at one by name.
            .children(ROW.into_iter().map(|(n, size)| {
                div()
                    .id(SharedString::from(format!("pal-{n}")))
                    .test_support()
                    .flex_none()
                    .w(relative(size / across))
                    .aspect_square()
            }))
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, cx| {
                        let _ = view.update(cx, |scene, cx| scene.paint(bounds, window, cx));
                    },
                )
                .absolute()
                .inset_0(),
            )
    }
}
