//! One character's body: what it attends to goes in, a pose comes out. Eyes lead, the head
//! follows late and really turns, the body barely; ears, clothes and arms arrive after. All of
//! it is springs, so nothing starts or stops at once.

use std::collections::VecDeque;
use std::sync::Arc;

use crate::rig::{UNITS, sstep};
use crate::warp::{Motion, Node, Pose, Puppet, Skin};

/// A part that follows late: how fast, how damped, how much of the lag shows.
pub type Lag = (f32, f32, f32);

/// What makes one character move unlike its neighbour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Temper {
    /// How far the eyes turn before the head has to: under 1 for big, soft eyes.
    pub eye_reach: f32,
    /// How fast the eyes get there.
    pub eye_speed: f32,
    /// How fast the head follows, how damped, and how long after the eyes it starts.
    pub head_speed: f32,
    pub head_damping: f32,
    pub head_delay: f32,
    pub head_gain: f32,
    /// After the pointer: how much head, how much later, how softly.
    pub follow: (f32, f32, f32),
    /// The head tilts into a turn.
    pub tilt: f32,
    pub body_speed: f32,
    pub ears: [Lag; 2],
    pub accessory: Lag,
    pub arms: [Lag; 2],
    pub legs: Lag,
    /// A breath: how long, how deep.
    pub breath: (f32, f32),
    /// Between blinks, in seconds: at least, at most.
    pub blink: (f32, f32),
    /// How high it hops, in its own heights.
    pub hop: f32,
    pub greeting: Greeting,
}

/// What a character does when the pointer comes to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Greeting {
    /// Off the floor, as high as it hops.
    Hop,
    /// Ears straight up and a small hop.
    EarsUp,
    /// As a cat does at someone it likes, head to one side.
    SlowBlink,
    /// A little dance on the spot, gills out.
    Wiggle,
    /// Head down and to the side, looking up from under its lids.
    Shy,
    /// One slow nod.
    Nod,
    /// Taller, chest out, eyes wide.
    Puff,
    /// Its throat swells twice, eyes wide.
    Croak,
}

/// Quick and curious.
pub const FOX_TEMPER: Temper = Temper {
    eye_reach: 1.,
    eye_speed: 75.,
    head_speed: 13.5,
    head_damping: 0.60,
    head_delay: 0.19,
    head_gain: 1.,
    follow: (0.55, 0., 1.),
    tilt: 0.050,
    body_speed: 6.5,
    ears: [(15., 0.34, 0.50), (18., 0.30, 0.46)],
    accessory: (15., 0.36, 0.45),
    arms: [(14., 0.40, 0.40), (16., 0.42, 0.36)],
    legs: (15., 0.45, 0.26),
    breath: (3.4, 0.100),
    blink: (2.6, 5.5),
    hop: 0.17,
    greeting: Greeting::Hop,
};

/// Soft and unhurried.
pub const KITTEN_TEMPER: Temper = Temper {
    eye_reach: 0.72,
    eye_speed: 55.,
    head_speed: 10.5,
    head_damping: 0.78,
    head_delay: 0.16,
    head_gain: 1.,
    follow: (1., 0.20, 0.72),
    tilt: 0.035,
    body_speed: 4.5,
    ears: [(19., 0.40, 0.50), (22., 0.38, 0.45)],
    accessory: (9.5, 0.25, 1.2),
    arms: [(13., 0.45, 0.45), (14.5, 0.45, 0.42)],
    legs: (13., 0.5, 0.5),
    breath: (4.7, 0.088),
    blink: (3.0, 6.5),
    hop: 0.12,
    greeting: Greeting::SlowBlink,
};

/// Alert, a little nervous: quick eyes, and long ears that swing wide and take their time.
pub const BUNNY_TEMPER: Temper = Temper {
    eye_reach: 0.9,
    eye_speed: 85.,
    head_speed: 15.,
    head_damping: 0.62,
    head_delay: 0.12,
    head_gain: 0.9,
    follow: (0.7, 0.05, 0.9),
    tilt: 0.040,
    body_speed: 6.,
    ears: [(8.5, 0.24, 0.75), (7., 0.21, 0.9)],
    accessory: (15., 0.4, 0.),
    arms: [(15., 0.40, 0.40), (16.5, 0.42, 0.36)],
    legs: (16., 0.45, 0.30),
    breath: (2.9, 0.085),
    blink: (2.2, 4.6),
    hop: 0.15,
    greeting: Greeting::EarsUp,
};

/// Dreamy: everything a beat late and soft, and gills that trail behind like weed in water.
pub const AXOLOTL_TEMPER: Temper = Temper {
    eye_reach: 0.8,
    eye_speed: 42.,
    head_speed: 8.,
    head_damping: 0.85,
    head_delay: 0.26,
    head_gain: 0.85,
    follow: (0.85, 0.32, 0.6),
    tilt: 0.045,
    body_speed: 3.6,
    ears: [(6., 0.30, 1.1), (6.8, 0.28, 1.0)],
    accessory: (15., 0.4, 0.),
    arms: [(11., 0.50, 0.50), (12., 0.50, 0.46)],
    legs: (12., 0.5, 0.5),
    breath: (5.4, 0.095),
    blink: (3.6, 7.5),
    hop: 0.10,
    greeting: Greeting::Wiggle,
};

/// Big, gentle and shy: a heavy head, a deep breath, and a tuft and a scarf that arrive last.
pub const YETI_TEMPER: Temper = Temper {
    eye_reach: 0.85,
    eye_speed: 50.,
    head_speed: 8.5,
    head_damping: 0.82,
    head_delay: 0.24,
    head_gain: 0.85,
    follow: (0.8, 0.38, 0.6),
    tilt: 0.030,
    body_speed: 3.8,
    ears: [(9., 0.25, 0.9), (9., 0.25, 0.)],
    accessory: (9., 0.26, 1.1),
    arms: [(11., 0.50, 0.50), (12., 0.52, 0.46)],
    legs: (12., 0.55, 0.5),
    breath: (5.0, 0.110),
    blink: (3.4, 7.0),
    hop: 0.09,
    greeting: Greeting::Shy,
};

/// Placid, then sudden: it stares, turns its eyes long before its head, and really jumps.
pub const FROG_TEMPER: Temper = Temper {
    eye_reach: 1.,
    eye_speed: 60.,
    head_speed: 9.,
    head_damping: 0.75,
    head_delay: 0.30,
    head_gain: 0.7,
    follow: (0.45, 0.40, 0.7),
    tilt: 0.020,
    body_speed: 4.,
    ears: [(15., 0.4, 0.), (15., 0.4, 0.)],
    accessory: (15., 0.4, 0.),
    arms: [(13., 0.45, 0.30), (14.5, 0.45, 0.28)],
    legs: (17., 0.40, 0.35),
    breath: (4.0, 0.120),
    blink: (4.5, 9.0),
    hop: 0.17,
    greeting: Greeting::Croak,
};

/// Steady and thoughtful: measured turns, small round ears that barely give.
pub const BEAR_TEMPER: Temper = Temper {
    eye_reach: 0.66,
    eye_speed: 52.,
    head_speed: 9.5,
    head_damping: 0.80,
    head_delay: 0.22,
    head_gain: 0.62,
    follow: (0.9, 0.25, 0.7),
    tilt: 0.028,
    body_speed: 4.2,
    ears: [(20., 0.45, 0.35), (22., 0.45, 0.32)],
    accessory: (15., 0.4, 0.),
    arms: [(12., 0.50, 0.45), (13., 0.50, 0.42)],
    legs: (13., 0.5, 0.45),
    breath: (4.4, 0.100),
    blink: (3.2, 6.2),
    hop: 0.10,
    greeting: Greeting::Nod,
};

/// Proud and sharp: the head snaps round and stops, nothing on it sways, the small arms do.
pub const DRAGON_TEMPER: Temper = Temper {
    eye_reach: 1.,
    eye_speed: 70.,
    head_speed: 14.5,
    head_damping: 0.70,
    head_delay: 0.15,
    head_gain: 0.82,
    follow: (0.65, 0.10, 0.9),
    tilt: 0.055,
    body_speed: 5.5,
    ears: [(15., 0.4, 0.), (15., 0.4, 0.)],
    accessory: (15., 0.4, 0.),
    arms: [(17., 0.35, 0.50), (18.5, 0.36, 0.46)],
    legs: (15., 0.45, 0.30),
    breath: (3.8, 0.105),
    blink: (2.8, 5.8),
    hop: 0.13,
    greeting: Greeting::Puff,
};

/// A character's temper by its name in the pictures' files.
pub fn temper(name: &str) -> Option<Temper> {
    Some(match name {
        "kitten" => KITTEN_TEMPER,
        "bunny" => BUNNY_TEMPER,
        "axolotl" => AXOLOTL_TEMPER,
        "yeti" => YETI_TEMPER,
        "frog" => FROG_TEMPER,
        "bear" => BEAR_TEMPER,
        "dragon" => DRAGON_TEMPER,
        "fox" => FOX_TEMPER,
        _ => return None,
    })
}

/// How far a full look turns the head, in radians.
const YAW: f32 = 0.30;
const PITCH: f32 = 0.23;
/// Once the head has turned it carries the look, and the eyes come back to rest.
const HEAD_SHARE: f32 = 0.80;
/// The springs' own step. A frame is several of these, whatever its length.
const TICK: f32 = 1. / 240.;
/// A character that has just appeared eases into its breath and drift over this long.
const WAKE: f32 = 1.2;

/// What a character attends to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Attention {
    /// A direction: right and down are positive, 1 is as far as it looks.
    Toward(f32, f32),
    /// A place on the page.
    At(f32, f32),
    /// The pointer, wherever it is.
    Pointer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blink {
    Full,
    /// As a cat does at someone it likes.
    Slow,
}

impl Blink {
    /// A lid's way down and up, `u` seconds in: quick down, a beat shut, slower up. A lid is
    /// half way for two frames at most, or it reads as bored.
    fn lid(self, u: f32) -> f32 {
        let (down, shut, up) = match self {
            Blink::Full => (0.05, 0.035, 0.085),
            Blink::Slow => (0.075, 0.08, 0.125),
        };
        if u < 0. {
            0.
        } else if u < down {
            sstep(0., 1., u / down)
        } else if u < down + shut {
            1.
        } else if u < down + shut + up {
            (1. - (u - down - shut) / up).powf(2.2)
        } else {
            0.
        }
    }
}

/// Where a character stands on the page, in the page's own lengths.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Place {
    /// The middle of it.
    pub x: f32,
    /// Where its feet are.
    pub floor: f32,
    /// Its picture's side.
    pub size: f32,
}

/// What a director holds a character in until it says otherwise. All zero is at ease.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hold {
    pub tilt: f32,
    /// Lids: upper and lower, 0 to 1, and how fast they go there.
    pub lids: (f32, f32),
    pub lid_speed: f32,
    pub brow: f32,
    pub pop: f32,
    pub cheek: f32,
    /// Ears: apart, and up or down, in units.
    pub ears: (f32, f32),
    pub nod: f32,
    pub lean: f32,
    pub sway: f32,
    /// Taller than it stands, as a share of its legs and belly. Less than 0: it sinks.
    pub tall: f32,
    /// A breath held on top of its own.
    pub chest: f32,
    /// The head lower on the body, in units.
    pub dip: f32,
    /// It blinks by itself.
    pub blinks: bool,
}

impl Default for Hold {
    fn default() -> Self {
        Self {
            tilt: 0.,
            lids: (0., 0.),
            lid_speed: 16.,
            brow: 0.,
            pop: 0.,
            cheek: 0.,
            ears: (0., 0.),
            nod: 0.,
            lean: 0.,
            sway: 0.,
            tall: 0.,
            chest: 0.,
            dip: 0.,
            blinks: true,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Spring {
    x: f32,
    v: f32,
}

impl Spring {
    fn step(&mut self, to: f32, speed: f32, damping: f32, dt: f32) -> f32 {
        self.v += (speed * speed * (to - self.x) - 2. * damping * speed * self.v) * dt;
        self.x += self.v * dt;
        self.x
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Spring2 {
    x: Spring,
    y: Spring,
}

impl Spring2 {
    fn step(&mut self, to: (f32, f32), speed: f32, damping: f32, dt: f32) -> (f32, f32) {
        (
            self.x.step(to.0, speed, damping, dt),
            self.y.step(to.1, speed, damping, dt),
        )
    }

    fn at(&self) -> (f32, f32) {
        (self.x.x, self.y.x)
    }
}

/// The same numbers every run.
pub(crate) struct Dice(u64);

impl Dice {
    pub(crate) fn new(seed: u64) -> Self {
        Dice(seed ^ 0x5bd1_e995_0000)
    }

    pub(crate) fn roll(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 40) as f32 / (1u64 << 24) as f32
    }

    pub(crate) fn between(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.roll()
    }
}

/// Smooth and slow, between -1 and 1, the same every run.
fn drift(t: f64, seed: u32) -> f32 {
    let whole = t.floor();
    let f = (t - whole) as f32;
    let at = |k: i64| {
        let mut h = (k as u32).wrapping_mul(0x9e37_79b1) ^ seed.wrapping_mul(0x85eb_ca6b);
        h ^= h >> 15;
        h = h.wrapping_mul(0x2c1b_3c6d);
        h ^= h >> 12;
        h = h.wrapping_mul(0x297a_2d39);
        h ^= h >> 15;
        (h >> 8) as f32 / (1u32 << 23) as f32 - 1.
    };
    let (a, b) = (at(whole as i64), at(whole as i64 + 1));
    a + (b - a) * f * f * (3. - 2. * f)
}

fn long(v: (f32, f32)) -> f32 {
    v.0.hypot(v.1)
}

/// What a hop does to the body at one moment.
#[derive(Default)]
struct Hop {
    squash: f32,
    lift: f32,
    nod: f32,
    air: f32,
    lean: f32,
    reach: f32,
}

pub struct Actor {
    pub temper: Temper,
    pub place: Place,
    pub hold: Hold,
    /// How much its head and weight wander while it stands: 1 as designed, 0 not at all.
    pub drift: f32,
    skin: Arc<Skin>,
    /// Where each late part is fastened: ears, accessory, arms, hips.
    anchors: [Node; 6],
    late: Option<[(Spring, Spring); 6]>,
    dice: Dice,
    seed: u32,
    t: f64,
    owed: f32,
    attention: Attention,
    pace: f32,
    flick: (f32, f32),
    next_flick: f64,
    eyes: Spring2,
    head: Spring2,
    /// Where it was looking, for the head to follow late.
    looked: VecDeque<(f64, (f32, f32))>,
    home: f32,
    roll: Spring,
    turn: Spring,
    sway: Spring,
    lids: Spring2,
    tall: Spring,
    chest: Spring,
    dip: Spring,
    brow: Spring,
    pop: Spring,
    cheek: Spring,
    ears: Spring2,
    head_breath: Spring,
    breath: f32,
    blinks: Vec<(f64, Blink)>,
    next_blink: f64,
    hop: Option<(f64, f32)>,
    bobs: Vec<(f64, f32)>,
    air: f32,
    pose: Pose,
}

/// Where a character's loose parts hang from.
fn anchors(skin: &Skin) -> [Node; 6] {
    let rig = *skin.rig();
    let at = |(x, y): (f32, f32)| skin.node(x, y);
    // A side with nothing loose on it follows the top of the head, and moves nothing.
    let ear = |side: usize| {
        let top = (rig.head.0, rig.head.1 - rig.head.3);
        rig.ears[side].first().map_or(top, |(part, _)| part.base)
    };
    [
        at(ear(0)),
        at(ear(1)),
        at(rig.accessory.anchor()),
        at(rig.arms[0].base),
        at(rig.arms[1].base),
        at((UNITS / 2., rig.hip)),
    ]
}

impl Actor {
    /// `seed` sets when it blinks, where its breath starts and how it drifts: give each
    /// character its own.
    pub fn new(temper: Temper, puppet: &Puppet, seed: u32) -> Self {
        let skin = puppet.skin();
        let anchors = anchors(&skin);
        let mut dice = Dice::new(seed as u64);
        let next_blink = dice.between(0.6, 2.5) as f64;
        let breath = dice.roll();
        Self {
            temper,
            place: Place {
                x: 0.,
                floor: 0.,
                size: UNITS,
            },
            hold: Hold::default(),
            drift: 1.,
            skin,
            anchors,
            late: None,
            dice,
            seed,
            t: 0.,
            owed: 0.,
            attention: Attention::Toward(0., 0.),
            pace: 1.,
            flick: (0., 0.),
            next_flick: 1.,
            eyes: Spring2::default(),
            head: Spring2::default(),
            looked: VecDeque::new(),
            home: 0.,
            roll: Spring::default(),
            turn: Spring::default(),
            sway: Spring::default(),
            lids: Spring2::default(),
            tall: Spring::default(),
            chest: Spring::default(),
            dip: Spring::default(),
            brow: Spring::default(),
            pop: Spring::default(),
            cheek: Spring::default(),
            ears: Spring2::default(),
            head_breath: Spring::default(),
            breath,
            blinks: vec![],
            next_blink,
            hop: None,
            bobs: vec![],
            air: 0.,
            pose: Pose::default(),
        }
    }

    /// The same character goes on as it is in `puppet`, its picture made at another size.
    pub fn fit(&mut self, puppet: &Puppet) {
        self.skin = puppet.skin();
        self.anchors = anchors(&self.skin);
    }

    // ---- cues ---------------------------------------------------------------------------

    /// Attend to something else. `pace` under 1 is a slower turn.
    pub fn look(&mut self, at: Attention, pace: f32) {
        self.attention = at;
        self.pace = pace.max(0.05);
    }

    pub fn blink(&mut self, after: f32, kind: Blink) {
        self.blinks.push((self.t + after as f64, kind));
    }

    /// When its blinks begin, in seconds from now: those under way (before now) and those it
    /// was asked for, then its own next one, if it blinks by itself.
    pub fn blinks_due(&self) -> Vec<f32> {
        let mut due: Vec<f32> = (self.blinks.iter())
            .map(|(at, _)| (at - self.t) as f32)
            .collect();
        if self.hold.blinks {
            due.push((self.next_blink - self.t) as f32);
        }
        due
    }

    /// Its own next blink comes `by` seconds later.
    pub fn put_off_blink(&mut self, by: f32) {
        self.next_blink += by.max(0.) as f64;
    }

    /// How long after it is told to look somewhere its head starts to go.
    pub fn head_delay(&self) -> f32 {
        self.temper.head_delay
    }

    /// Hop, as high as its temper has it or `height` of its own heights.
    pub fn hop(&mut self, height: Option<f32>) {
        self.hop = Some((self.t, height.unwrap_or(self.temper.hop)));
    }

    /// A small give in the knees, as when a neighbour lands.
    pub fn bob(&mut self, amount: f32, after: f32) {
        self.bobs.push((self.t + after as f64, amount));
    }

    /// Where its face is on the page, now.
    pub fn face(&self) -> (f32, f32) {
        let Place { x, floor, size } = self.place;
        (x, floor - 0.55 * size - self.pose.lift * size / UNITS)
    }

    /// How far off the floor: 0 standing, 1 at the top of a hop.
    pub fn in_the_air(&self) -> f32 {
        self.air
    }

    pub fn pose(&self) -> Pose {
        self.pose
    }

    /// Whether its head or body is doing something of its own: a hop, a turn, following
    /// something. One that isn't only breathes and drifts, and can be drawn less often.
    pub fn acting(&self) -> bool {
        self.hop.is_some()
            || !self.bobs.is_empty()
            || self.attention != Attention::Toward(0., 0.)
            || long(self.head.at()) > 0.16
    }

    /// Whether some of it is moving fast enough to want every frame of the screen: a hop, a
    /// head on its way, eyes that jump. A held look, a blink and a breath are as good at half
    /// as many.
    pub fn quick(&self) -> bool {
        let fast = |s: &Spring, by: f32| s.v.abs() > by;
        self.hop.is_some()
            || !self.bobs.is_empty()
            || fast(&self.head.x, 0.4)
            || fast(&self.head.y, 0.4)
            || fast(&self.eyes.x, 3.5)
            || fast(&self.eyes.y, 3.5)
            || fast(&self.turn, 0.12)
            || fast(&self.roll, 0.1)
            || fast(&self.sway, 15.)
            || fast(&self.tall, 0.12)
            || fast(&self.chest, 0.12)
            || fast(&self.dip, 25.)
    }

    /// Whether anything but breath and drift is going on, its eyes and lids included: a page
    /// where nobody is busy can look again less often.
    pub fn busy(&self) -> bool {
        let quiet = |s: &Spring, to: f32, by: f32| (s.x - to).abs() < by && s.v.abs() < by * 4.;
        self.acting()
            || !self.blinks.is_empty()
            || !quiet(&self.eyes.x, self.flick.0, 0.01)
            || !quiet(&self.eyes.y, self.flick.1, 0.01)
            || self.lids.x.x > 0.01
            || self.lids.y.x > 0.01
    }

    // ---- time ---------------------------------------------------------------------------

    /// `dt` seconds on. `pointer` is where the pointer is on the page, if it is over it.
    pub fn step(&mut self, dt: f32, pointer: Option<(f32, f32)>) -> Pose {
        // A page that was away doesn't make up for it.
        self.owed += dt.clamp(0., 0.1);
        while self.owed >= TICK {
            self.owed -= TICK;
            self.tick(TICK, pointer);
        }
        self.pose
    }

    fn target(&self, pointer: Option<(f32, f32)>) -> (f32, f32) {
        let to = match (self.attention, pointer) {
            (Attention::Toward(x, y), _) => return (x, y),
            (Attention::At(x, y), _) => (x, y),
            (Attention::Pointer, Some(at)) => at,
            (Attention::Pointer, None) => return (0., 0.),
        };
        let Place { x, floor, size } = self.place;
        let size = size.max(1.);
        (
            ((to.0 - x) / size * 0.95).tanh(),
            ((to.1 - (floor - 0.55 * size)) / size * 0.95).tanh(),
        )
    }

    fn hopping(&mut self, t: f64) -> Hop {
        let Some((from, height)) = self.hop else {
            return Hop::default();
        };
        // Down into the legs, off, in the air, and the landing rings out.
        let (crouch, launch, flight, deep) = (0.21, 0.07, 0.36, 0.15);
        let u = (t - from) as f32;
        if u < crouch {
            let e = sstep(0., 1., u / crouch);
            return Hop {
                squash: deep * e.powf(1.2),
                nod: 0.30 * e,
                lean: -0.020 * e,
                ..Hop::default()
            };
        }
        if u < crouch + launch {
            // Still gathering speed as the feet leave.
            let k = (u - crouch) / launch;
            let e = k.powf(1.7);
            return Hop {
                squash: deep + (-0.11 - deep) * e,
                nod: 0.30 - 0.75 * k,
                lean: -0.020 + 0.055 * e,
                ..Hop::default()
            };
        }
        if u < crouch + launch + flight {
            let a = (u - crouch - launch) / flight;
            let up = 4. * a * (1. - a);
            return Hop {
                squash: -0.11 + 0.08 * sstep(0., 0.5, a) - 0.04 * sstep(0.62, 1., a),
                lift: height * UNITS * up,
                nod: -0.45 * (1. - sstep(0.3, 0.9, a)),
                air: up,
                lean: 0.035 - 0.022 * sstep(0.4, 1., a),
                reach: 5. * sstep(0.45, 0.97, a),
            };
        }
        let v = u - crouch - launch - flight;
        if v > 0.9 {
            self.hop = None;
            return Hop::default();
        }
        Hop {
            squash: 0.30 * (-10.5 * v).exp() * (21. * v).sin() - 0.07 * (-34. * v).exp(),
            nod: 0.35 * (-9. * v).exp(),
            lean: 0.013 * (-7. * v).exp() * (13. * v).cos(),
            ..Hop::default()
        }
    }

    fn tick(&mut self, dt: f32, pointer: Option<(f32, f32)>) {
        let temper = self.temper;
        self.t += dt as f64;
        let t = self.t;
        let awake = sstep(0., WAKE, t as f32);
        let target = self.target(pointer);
        // Coming back is slower than leaving.
        let back = if long(target) < long(self.eyes.at()) - 0.12 {
            0.62
        } else {
            1.
        };
        let pace = self.pace * back;
        // A held look is never frozen: the eyes keep finding small new points.
        if t > self.next_flick {
            self.flick = (
                self.dice.between(-0.055, 0.055),
                self.dice.between(-0.03, 0.03),
            );
            self.next_flick = t + self.dice.between(0.7, 2.1) as f64;
        }
        let eyes = self.eyes.step(
            (target.0 + self.flick.0, target.1 + self.flick.1),
            temper.eye_speed * pace,
            1.,
            dt,
        );
        self.looked.push_back((t, target));
        // After something that moves each has its own way: how much head, how late, how softly.
        let (much, later, soft) = if self.attention == Attention::Pointer && pointer.is_some() {
            temper.follow
        } else {
            (1., 0., 1.)
        };
        let since = t - ((temper.head_delay + later) / pace) as f64;
        while self.looked.len() > 2 && self.looked[1].0 < since {
            self.looked.pop_front();
        }
        let late = self.looked[0].1;
        // A glance is eyes only; a look takes the head along.
        let amount = sstep(0.08, 0.42, long(late)) * temper.head_gain * much;
        let mut hop = self.hopping(t);
        for &(at, amount) in &self.bobs {
            let v = (t - at) as f32;
            if v > 0. {
                hop.squash += amount * (-10. * v).exp() * (20. * v).sin();
            }
        }
        self.bobs.retain(|(at, _)| t - at < 0.7);
        // The head drifts a hair, slower than a breath.
        let seed = self.seed.wrapping_mul(4);
        let wander = awake * self.drift;
        let want = (
            late.0 * amount + 0.075 * wander * drift(t * 0.23, seed),
            late.1 * amount + 0.055 * wander * drift(t * 0.19, seed + 1),
        );
        let drift_roll = 0.010 * wander * drift(t * 0.17, seed + 2);
        // It comes home at about half the speed it left with.
        let homing = if long(want) < long(self.head.at()) - 0.05 {
            1.
        } else {
            0.
        };
        self.home += (homing - self.home) * (dt * 14.).min(1.);
        let head_speed = temper.head_speed * self.pace * (1. - 0.58 * self.home) * soft;
        let head = self.head.step(
            (want.0, want.1 + hop.nod + self.hold.nod),
            head_speed,
            temper.head_damping + 0.12 * self.home,
            dt,
        );
        let roll = self.roll.step(
            temper.tilt * head.0 / temper.head_gain.max(0.1)
                + self.hold.tilt
                + drift_roll
                + hop.lean,
            head_speed * 0.62,
            0.55,
            dt,
        );
        let turn = self.turn.step(
            0.30 * head.0,
            temper.body_speed * self.pace * (1. - 0.4 * self.home),
            0.85,
            dt,
        );
        let sway = self.sway.step(
            self.hold.sway + 3. * head.0 + 2.2 * wander * drift(t * 0.13, seed + 3),
            4.2,
            0.72,
            dt,
        );
        // Blinks: its own, and now and then two.
        if self.hold.blinks && t > self.next_blink {
            self.blinks.push((t, Blink::Full));
            self.next_blink = t + self.dice.between(temper.blink.0, temper.blink.1) as f64;
            if self.dice.roll() < 0.15 {
                self.blinks.push((t + 0.30, Blink::Full));
            }
        }
        let blink = self
            .blinks
            .iter()
            .map(|&(at, kind)| kind.lid((t - at) as f32))
            .fold(0., f32::max);
        self.blinks.retain(|(at, _)| t - at < 0.6);
        let lids = self.lids.step(self.hold.lids, self.hold.lid_speed, 1., dt);
        let brow = self.brow.step(self.hold.brow, 18., 0.6, dt);
        let pop = self.pop.step(self.hold.pop, 20., 0.6, dt);
        let ears = self.ears.step(self.hold.ears, 20., 0.5, dt);
        let cheek = self.cheek.step(self.hold.cheek, 13., 0.8, dt);
        let tall = self.tall.step(self.hold.tall, 13., 0.55, dt);
        let chest = self.chest.step(self.hold.chest, 14., 0.7, dt);
        let dip = self.dip.step(self.hold.dip, 12., 0.7, dt);
        // Breath: in a little quicker than out, and it never stops.
        let (period, deep) = temper.breath;
        self.breath = (self.breath + dt / period).fract();
        let full = if self.breath < 0.40 {
            0.5 - 0.5 * (std::f32::consts::PI * self.breath / 0.40).cos()
        } else {
            0.5 + 0.5 * (std::f32::consts::PI * (self.breath - 0.40) / 0.60).cos()
        };
        let breath = deep * full * awake + chest;
        let head_breath = self.head_breath.step(breath, 6.5, 1., dt);
        // An eye has an end to its turn, and nears it softly.
        let reach = temper.eye_reach;
        let eye = |g: f32, h: f32| reach * (1.45 / reach * (g - HEAD_SHARE * h)).tanh();
        let mut pose = Pose {
            yaw: YAW * head.0,
            pitch: PITCH * head.1,
            roll,
            hx: 11. * head.0,
            // The chest lifts the shoulders; the head rides it, less and later.
            hy: 4. * head.1 + 97.5 * (breath - 0.62 * head_breath) + dip,
            gx: eye(eyes.0, head.0),
            gy: eye(eyes.1, head.1),
            lid: blink.max(lids.0).clamp(0., 1.),
            lid_lo: lids.1.clamp(0., 1.),
            brow,
            pop,
            cheek,
            breath,
            squash: hop.squash - tall,
            lift: hop.lift,
            byaw: turn,
            sway,
            lean: self.hold.lean + hop.lean,
            ..Pose::default()
        };
        // What hangs off the body follows where it is fastened, late.
        let motion = Motion::of(&pose);
        let now = self.anchors.map(|node| {
            let (dx, dy) = self.skin.moved(&node, &motion);
            (dx, dy - pose.lift)
        });
        let late = self
            .late
            .get_or_insert_with(|| now.map(|(x, y)| (Spring { x, v: 0. }, Spring { x: y, v: 0. })));
        let lags = [
            temper.ears[0],
            temper.ears[1],
            temper.accessory,
            temper.arms[0],
            temper.arms[1],
            temper.legs,
        ];
        let mut behind = [(0f32, 0f32); 6];
        for (i, ((speed, damping, gain), (x, y))) in
            lags.into_iter().zip(late.iter_mut()).enumerate()
        {
            let at = (
                x.step(now[i].0, speed, damping, dt),
                y.step(now[i].1, speed, damping, dt),
            );
            behind[i] = ((at.0 - now[i].0) * gain, (at.1 - now[i].1) * gain);
        }
        let [e0, e1, acc, a0, a1, legs] = behind;
        pose.legs = legs.1 + hop.reach;
        // Ears splay as they are pushed down and draw in as they float. What is loose only
        // goes so far from where it grows: further would pull it out of shape.
        let soft = |v: f32, most: f32| most * (v / most).tanh();
        pose.ear = [
            (
                soft(e0.0 - 0.45 * e0.1, 14.) - ears.0,
                soft(0.7 * e0.1, 9.) + ears.1,
            ),
            (
                soft(e1.0 + 0.45 * e1.1, 14.) + ears.0,
                soft(0.7 * e1.1, 9.) + ears.1,
            ),
        ];
        pose.acc = (acc.0, acc.1 * 0.6);
        pose.arm = [
            (soft(a0.0 + 0.3 * a0.1, 16.), soft(a0.1, 16.)),
            (soft(a1.0 - 0.3 * a1.1, 16.), soft(a1.1, 16.)),
        ];
        self.air = hop.air;
        self.pose = pose;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rig::{FOX, KITTEN, NAMES, Rig, rig};
    use crate::warp::tests::puppet;

    const FRAME: f32 = 1. / 60.;

    fn fox(seed: u32) -> Actor {
        Actor::new(FOX_TEMPER, &puppet(&FOX, 124), seed)
    }

    fn after(actor: &mut Actor, seconds: f32) -> Pose {
        for _ in 0..(seconds * 60.).round() as usize {
            actor.step(FRAME, None);
        }
        actor.pose()
    }

    #[test]
    fn it_starts_from_the_picture() {
        for seed in 1..=8 {
            let mut actor = fox(seed);
            assert_eq!(actor.pose(), Pose::default());
            let first = actor.step(FRAME, None);
            assert!(first.breath < 0.001 && first.yaw.abs() < 0.002 && first.gx.abs() < 0.01);
            assert!(first.hy.abs() < 0.2 && first.sway.abs() < 0.05 && first.lift == 0.);
            assert!(first.ear[0].0.abs() < 0.05 && first.legs.abs() < 0.05);
        }
    }

    #[test]
    fn the_eyes_go_first_and_the_head_follows() {
        for name in NAMES {
            let (temper, rig) = (temper(name).unwrap(), rig(name).unwrap());
            let mut actor = Actor::new(temper, &puppet(rig, 124), 3);
            actor.hold.blinks = false;
            let rest = after(&mut actor, 3.);
            actor.look(Attention::Toward(0.9, 0.), 1.);
            let (mut eyes, mut head, mut turned) = (None, None, 0f32);
            for frame in 0..120 {
                let pose = actor.step(FRAME, None);
                if eyes.is_none() && pose.gx - rest.gx > 0.4 {
                    eyes = Some(frame);
                }
                if head.is_none() && pose.yaw - rest.yaw > 0.05 {
                    head = Some(frame);
                }
                turned = turned.max(pose.yaw);
            }
            let (eyes, head) = (eyes.expect("the eyes went"), head.expect("the head went"));
            assert!(eyes <= 8, "{name}'s eyes took {eyes} frames");
            assert!(
                head >= eyes + 6,
                "{name}'s head started at {head}, the eyes were there at {eyes}"
            );
            let least = 0.7 * YAW * temper.head_gain;
            assert!(turned > least, "{name}'s head really turns: {turned}");
            // And once the head is there the eyes are near rest in it again: nearer, the further
            // the head turns.
            assert!(
                actor.pose().gx < 0.5 + 0.6 * (1. - temper.head_gain),
                "{name}"
            );
        }
    }

    #[test]
    fn a_glance_is_eyes_only() {
        let mut actor = fox(2);
        actor.hold.blinks = false;
        let rest = after(&mut actor, 3.);
        actor.look(Attention::Toward(0.07, 0.), 1.);
        let pose = after(&mut actor, 1.);
        assert!((actor.eyes.x.x - actor.flick.0 - 0.07).abs() < 0.01);
        assert!((pose.yaw - rest.yaw).abs() < 0.03);
    }

    #[test]
    fn nothing_jumps_from_one_frame_to_the_next() {
        let mut actor = fox(5);
        actor.place = Place {
            x: 300.,
            floor: 400.,
            size: 204.,
        };
        let mut last = actor.pose();
        let mut highest = 0f32;
        for frame in 0..1500 {
            match frame {
                200 => actor.look(Attention::Toward(-0.9, 0.3), 1.),
                330 => actor.look(Attention::Pointer, 1.),
                700 => actor.hop(None),
                900 => actor.look(Attention::Toward(0., 0.), 1.),
                _ => {}
            }
            let pointer = (frame > 400).then(|| (300. + 250. * (frame as f32 * 0.05).sin(), 250.));
            let pose = actor.step(FRAME, pointer);
            let all = [
                pose.yaw,
                pose.pitch,
                pose.roll,
                pose.squash,
                pose.breath,
                pose.lift,
                pose.gx,
            ];
            assert!(all.iter().all(|v| v.is_finite()));
            assert!(
                (pose.yaw - last.yaw).abs() < 0.04,
                "the head jumped at {frame}"
            );
            assert!(
                (pose.hy - last.hy).abs() < 2.5,
                "the head dropped at {frame}"
            );
            assert!(
                (pose.squash - last.squash).abs() < 0.12,
                "the legs jumped at {frame}"
            );
            assert!(pose.lift >= 0. && pose.yaw.abs() < 0.4);
            highest = highest.max(pose.lift);
            last = pose;
        }
        // It went up about as far as its temper says, and it is back on its feet.
        assert!((highest - FOX_TEMPER.hop * UNITS).abs() < 2.);
        assert!(last.lift == 0. && last.squash.abs() < 0.005 && actor.in_the_air() == 0.);
    }

    #[test]
    fn it_never_stops_breathing() {
        let mut actor = Actor::new(KITTEN_TEMPER, &puppet(&KITTEN, 124), 4);
        let mut last = after(&mut actor, 2.).breath;
        let (mut still, mut least, mut most) = (0, f32::MAX, 0f32);
        for _ in 0..1200 {
            let breath = actor.step(FRAME, None).breath;
            still = if (breath - last).abs() < 1e-6 {
                still + 1
            } else {
                0
            };
            assert!(still < 3, "the chest stood still");
            (least, most, last) = (least.min(breath), most.max(breath), breath);
        }
        assert!(least < 0.002 && (most - KITTEN_TEMPER.breath.1).abs() < 0.002);
    }

    #[test]
    fn two_of_them_do_not_blink_or_breathe_together() {
        let blinks = |seed: u32| {
            let mut actor = fox(seed);
            let mut starts = vec![];
            let mut shut = false;
            for frame in 0..3600 {
                let now = actor.step(FRAME, None).lid > 0.5;
                if now && !shut {
                    starts.push(frame as i32);
                }
                shut = now;
            }
            starts
        };
        let (a, b) = (blinks(1), blinks(2));
        assert!(
            a.len() > 8 && b.len() > 8,
            "each blinks in a minute: {} and {}",
            a.len(),
            b.len()
        );
        let together = a
            .iter()
            .filter(|at| b.iter().any(|other| (*at - other).abs() <= 2))
            .count();
        assert!(
            together * 4 < a.len(),
            "{together} of {} blinks came together",
            a.len()
        );
        assert_eq!(blinks(7), blinks(7), "the same seed is the same character");
    }

    #[test]
    fn it_follows_the_pointer_and_the_kitten_later() {
        let reached = |temper: Temper, rig: &Rig| {
            let mut actor = Actor::new(temper, &puppet(rig, 124), 6);
            actor.place = Place {
                x: 100.,
                floor: 300.,
                size: 200.,
            };
            actor.hold.blinks = false;
            after(&mut actor, 3.);
            actor.look(Attention::Pointer, 1.);
            let mut at = None;
            for frame in 0..180 {
                let pose = actor.step(FRAME, Some((400., 190.)));
                if at.is_none() && pose.yaw > 0.06 {
                    at = Some(frame);
                }
            }
            (at.expect("the head followed"), actor.pose().yaw)
        };
        let (fox, fox_turn) = reached(FOX_TEMPER, &FOX);
        let (kitten, kitten_turn) = reached(KITTEN_TEMPER, &KITTEN);
        assert!(
            kitten >= fox + 6,
            "the kitten's head started at {kitten}, the fox's at {fox}"
        );
        assert!(
            kitten_turn > fox_turn,
            "the fox follows with its eyes more than its head"
        );
    }

    #[test]
    fn time_away_is_not_made_up() {
        let mut actor = fox(1);
        actor.step(30., None);
        assert!(actor.t <= 0.11);
    }

    #[test]
    fn standing_and_breathing_is_not_busy() {
        let mut actor = fox(3);
        actor.hold.blinks = false;
        // Its eyes still dart now and then; between two of those it only breathes.
        let rests = |actor: &mut Actor| {
            after(actor, 4.);
            (0..40).any(|_| {
                actor.step(FRAME, None);
                !actor.busy()
            })
        };
        assert!(rests(&mut actor));
        actor.look(Attention::Toward(0.8, 0.), 1.);
        actor.step(FRAME, None);
        assert!(actor.busy());
        actor.look(Attention::Toward(0., 0.), 1.);
        assert!(rests(&mut actor));
        actor.hop(None);
        assert!(actor.busy());
    }

    #[test]
    fn only_what_moves_fast_is_quick() {
        for seed in 1..=8 {
            // Standing: breath, blinks and the eyes' small darts never are.
            let mut actor = fox(seed);
            for frame in 0..20 * 60 {
                actor.step(FRAME, None);
                assert!(!actor.quick(), "quick at rest, frame {frame}, seed {seed}");
            }
            // A look is, on its way there and back, and not while it is held.
            actor.look(Attention::Toward(0.8, -0.2), 1.);
            let mut was = 0;
            for _ in 0..30 {
                actor.step(FRAME, None);
                was += actor.quick() as usize;
            }
            assert!(was > 10, "a look was quick for {was} frames");
            after(&mut actor, 3.);
            assert!(!actor.quick(), "a held look is quick, seed {seed}");
            actor.look(Attention::Toward(0., 0.), 1.);
            after(&mut actor, 0.2);
            assert!(actor.quick());
            after(&mut actor, 4.);
            assert!(!actor.quick());
            actor.hop(None);
            assert!(actor.quick());
        }
    }
}
