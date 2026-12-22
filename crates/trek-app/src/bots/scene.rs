//! The row of characters on the empty Bots page, each its one picture moved as a soft puppet
//! (`trek_puppet`). Mostly they stand and breathe; now and then one of them looks somewhere and
//! a neighbour notices. They look after a pointer that moves, each in its own way, the one it
//! comes to greets it, and the one a card under the pointer is about stands up straight.
//! Nothing here runs with motion off, in a window that is hidden or not in front, or scrolled
//! out of sight.
use super::cast::{self, Character};
use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::*;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};
use trek_puppet::{Actor, Around, Eyes, Order, Place, Pose, Puppet, Rig, Stage, Temper};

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
    /// What happens when, the same each time. None: different each time the page opens.
    seed: Option<u64>,
    /// How far, in pixels, a character may be from its picture before it gets a new one. 0: a
    /// new one by the clock instead, every frame while it acts and at `rest` while it doesn't.
    fine: f32,
}

/// In a shots build `TREK_BOTS_SCENE` changes the pace for a measurement, words with commas
/// between: `off` (the page as it was), `rest=15`, `drift=0`, `seed=4`, `fine=0`, `front=0`
/// (as if another window were in front).
fn pace() -> &'static Pace {
    static PACE: std::sync::LazyLock<Pace> = std::sync::LazyLock::new(|| {
        let mut pace = Pace {
            on: true,
            rest: 30.,
            drift: 1.,
            front: None,
            seed: None,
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
                    ("seed", Some(n)) => pace.seed = Some(n as u64),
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
pub(super) struct Lineup {
    /// The character something else under the pointer is about, by its number.
    pub(super) about: Option<u8>,
}

impl RenderOnce for Lineup {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scene = window.use_keyed_state("bots-scene", cx, |window, cx| Scene::new(window, cx));
        scene.update(cx, |scene, _| {
            scene.about = (self.about)
                .and_then(|n| scene.cast.iter().position(|member| ROW[member.seat].0 == n));
        });
        scene
    }
}

/// One of the row.
struct Member {
    /// Its place in `ROW`.
    seat: usize,
    character: Character,
    rig: &'static Rig,
    temper: Temper,
    /// Its side in points when the row has all its width.
    points: f32,
    body: Option<Body>,
}

/// Everyone in the row who has a rig.
fn members() -> Vec<Member> {
    let member = |(seat, (n, points)): (usize, (u8, f32))| {
        let character = Character::of(n);
        let key = character.who().key;
        Some(Member {
            seat,
            character,
            rig: trek_puppet::rig(key)?,
            temper: trek_puppet::temper(key)?,
            points,
            body: None,
        })
    };
    ROW.into_iter().enumerate().filter_map(member).collect()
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
    /// Who does what, and when.
    stage: Stage,
    /// When it last moved on. None: it wasn't moving.
    stepped: Option<Instant>,
    /// Where the pointer was, and when it last moved.
    pointer: (Point<Pixels>, Instant),
    /// It has moved since the page opened: one that was already there didn't come to anyone.
    came: bool,
    /// Which of the cast a card under the pointer is about.
    about: Option<usize>,
    /// A frame is already asked for.
    waiting: Rc<Cell<bool>>,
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
        let cast = members();
        let clock = || {
            let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
            since.map_or(1, |since| since.as_nanos() as u64)
        };
        let stage = Stage::new(cast.len(), pace().seed.unwrap_or_else(clock));
        let view = cx.weak_entity();
        Scene {
            cast,
            stage,
            stepped: None,
            pointer: (window.mouse_position(), Instant::now()),
            came: false,
            about: None,
            waiting: Default::default(),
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
            self.came = true;
        }
        let pointer = (mouse.x.as_f32(), mouse.y.as_f32());
        // They look after a pointer that moves, and home again once it has rested.
        let stirred = self.came && now - self.pointer.1 < Duration::from_millis(1600);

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
        let on = |&(x, wide): &(f32, f32)| {
            (x..x + wide).contains(&pointer.0) && (floor - wide..floor).contains(&pointer.1)
        };
        let over = (self.cast.iter()).position(|member| self.came && on(&boxes[member.seat]));

        let dark = cx.theme().mode.is_dark();
        let from = Instant::now();
        for member in &mut self.cast {
            let (x, wide) = boxes[member.seat];
            // A narrow window makes the row smaller: a smaller picture then, in steps, so
            // dragging the window's edge doesn't make a new one each frame.
            let share = ((unit * 4.).ceil() / 4.).clamp(0.25, 1.);
            let side = (member.points * share * scale).round().max(8.) as u32;
            if member.body.as_ref().is_none_or(|body| body.side != side) {
                // The same character goes on at its new size.
                let (image, actor) = match member.body.take() {
                    Some(body) => (body.image, Ok(body.actor)),
                    None => (None, Err(self.stage.number(member.seat))),
                };
                if let Some((_, image)) = image {
                    cx.drop_image(image, Some(window));
                }
                member.body = Body::new(member, side, pace.drift, actor);
            }
            if let Some(body) = &mut member.body {
                body.actor.place = Place {
                    x: x + wide / 2.,
                    floor,
                    size: wide,
                };
            }
        }
        if moving {
            let bodies = self
                .cast
                .iter_mut()
                .filter_map(|member| member.body.as_mut());
            let mut actors: Vec<&mut Actor> = bodies.map(|body| &mut body.actor).collect();
            let around = Around {
                pointer: Some(pointer),
                moving: stirred,
                over,
                perk: self.about,
            };
            self.stage.direct(&mut actors, dt, around);
        }
        let mut painted = vec![];
        for member in &mut self.cast {
            let (x, wide) = boxes[member.seat];
            let Some(body) = &mut member.body else {
                continue;
            };
            let pose = if !motion {
                None
            } else if moving {
                Some(body.actor.step(dt, Some(pointer)))
            } else {
                // Not in front: as it was last seen.
                body.image.as_ref().and_then(|(pose, _)| *pose)
            };
            let lift = pose.map_or(0., |pose| pose.lift);
            let redo = match (&body.image, &pose) {
                // A new picture when this one would look different: a breath moves a hundredth
                // of a pixel in a frame, and nobody sees it until it has added up.
                (Some((Some(drawn), _)), Some(pose)) if pace.fine > 0. => {
                    // One that only breathes moves so slowly that twice as far is still
                    // nothing to see, and it is half the pictures.
                    let fine = if body.actor.busy() {
                        pace.fine
                    } else {
                        2. * pace.fine
                    };
                    if body.puppet.apart(drawn, pose) >= fine {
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
            let grown = wide * scale / body.side as f32;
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

impl Member {
    /// Its eyes for a puppet. Without them it still moves, and looks ahead.
    fn eyes(&self) -> Eyes {
        let baked = self.character.eyes();
        baked
            .and_then(|bytes| Eyes::from_bytes(&bytes).ok())
            .unwrap_or_else(Eyes::none)
    }
}

impl Body {
    /// `member` at `side` pixels, `actor` going on in it if there was one, or else a new one
    /// with that number. None: there's no such picture.
    fn new(member: &Member, side: u32, drift: f32, actor: Result<Actor, u32>) -> Option<Self> {
        let picture = member.character.picture(cast::Pose::Open)?;
        let puppet = Puppet::new(
            member.rig,
            picture.as_raw(),
            member.eyes(),
            side,
            Order::Bgra,
        );
        let actor = match actor {
            Ok(mut actor) => {
                actor.fit(&puppet);
                actor
            }
            Err(number) => {
                // Each its own number, so no two blink and breathe together.
                let mut actor = Actor::new(member.temper, &puppet, number);
                actor.drift = drift;
                actor
            }
        };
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

#[cfg(test)]
mod tests {
    use super::{Body, ROW, members};
    use trek_puppet::Pose;

    #[test]
    fn everyone_in_the_row_has_a_rig_and_two_eyes() {
        let cast = members();
        assert_eq!(cast.len(), ROW.len());
        for member in &cast {
            let key = member.character.who().key;
            assert_eq!(member.eyes().count(), 2, "{key}");
        }
        let mut seats: Vec<u8> = ROW.iter().map(|(n, _)| *n).collect();
        seats.sort();
        assert_eq!(seats, [1, 2, 3, 4, 5, 6, 7, 8], "each of the eight, once");
    }

    #[test]
    fn standing_still_each_is_its_picture() {
        for member in &members() {
            let key = member.character.who().key;
            for side in [124, 204] {
                let mut body = Body::new(member, side, 1., Err(1)).expect(key);
                let (w, h) = body.puppet.size();
                let (mut still, mut drawn) =
                    (vec![0; (w * h * 4) as usize], vec![7; (w * h * 4) as usize]);
                body.puppet.still(&mut still);
                body.puppet.draw(&Pose::default(), &mut drawn);
                assert!(drawn == still, "the {key} at {side} moved without a reason");
                // And an actor that has only just come is where the picture is.
                assert_eq!(body.actor.pose(), Pose::default(), "{key}");
                // Looking aside changes it, so the eyes are there to move.
                let aside = Pose {
                    gx: 0.8,
                    ..Pose::default()
                };
                body.puppet.draw(&aside, &mut drawn);
                assert!(drawn != still, "the {key}'s eyes don't move");
            }
        }
    }

    #[test]
    fn every_card_is_about_someone_in_the_row() {
        for key in super::super::STARTERS {
            let role = trek_core::bots::role(key).expect(key);
            assert!(ROW.iter().any(|(n, _)| *n == role.pal), "{key}");
        }
    }
}
