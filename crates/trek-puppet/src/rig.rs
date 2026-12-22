//! Where a character's parts are, in the full-size frame's pixels.

/// A rig's units to a side of the picture.
pub const UNITS: f32 = 512.;
/// Where the feet stand.
pub const FEET: f32 = 504.;

/// 0 at `a`, 1 at `b`, eased both ends. `a` may be above `b`.
pub(crate) fn sstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// A part that hangs off the body: nothing at `base`, all of it at `tip`, `half` wide.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Capsule {
    pub base: (f32, f32),
    pub tip: (f32, f32),
    pub half: f32,
}

impl Capsule {
    /// How much of the part's own move a point takes.
    pub(crate) fn weight(&self, x: f32, y: f32) -> f32 {
        let (bx, by) = self.base;
        let (dx, dy) = (self.tip.0 - bx, self.tip.1 - by);
        let t = ((x - bx) * dx + (y - by) * dy) / (dx * dx + dy * dy);
        let tc = t.clamp(0., 1.25);
        let d = (x - (bx + tc * dx)).hypot(y - (by + tc * dy));
        sstep(0., 1., t.clamp(0., 1.)) * (1. - sstep(self.half * 0.75, self.half * 1.45, d))
    }
}

/// The parts that swing together, and how much of the swing each takes: a bent ear's flap more
/// than the ear, the lowest gill more than the top one.
pub type Loose = &'static [(Capsule, f32)];

/// How much of a swing a point takes, and how much of it is one of the parts at all.
pub(crate) fn loose(parts: Loose, x: f32, y: f32) -> (f32, f32) {
    // Where two parts meet a point takes the larger share, not both: a sum would stretch it.
    let (swing, there) = parts.iter().fold((0., 0.), |(swing, there), (part, gain)| {
        let w = part.weight(x, y);
        (swing + (gain * w).powi(4), there + w)
    });
    (swing.powf(0.25), there)
}

/// What it wears that moves by itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Accessory {
    None,
    /// On the head, loosest at its top.
    Hat {
        cx: f32,
        top: f32,
        half: f32,
        bottom: f32,
    },
    /// Hanging, as a scarf's end.
    Tail(Capsule),
}

impl Accessory {
    pub(crate) fn weight(&self, x: f32, y: f32) -> f32 {
        match *self {
            Accessory::None => 0.,
            Accessory::Hat {
                cx,
                top,
                half,
                bottom,
            } => sstep(bottom, top, y) * (1. - sstep(half * 0.8, half * 1.3, (x - cx).abs())),
            Accessory::Tail(c) => c.weight(x, y),
        }
    }

    /// Where it is fastened.
    pub(crate) fn anchor(&self) -> (f32, f32) {
        match *self {
            Accessory::None => (UNITS / 2., UNITS / 2.),
            Accessory::Hat { cx, bottom, .. } => (cx, bottom),
            Accessory::Tail(c) => c.base,
        }
    }
}

/// One character's geometry, picked by hand from its picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rig {
    /// The head as an ellipse: centre, half width, half height.
    pub head: (f32, f32, f32, f32),
    /// How deep the head is: what a turn moves its middle by.
    pub depth: f32,
    /// The muzzle stands out of the face: centre, radius, how far.
    pub muzzle: (f32, f32, f32, f32),
    /// From all head to all body, top to bottom.
    pub neck: (f32, f32),
    /// The head tilts about this.
    pub pivot: (f32, f32),
    /// What swings late on the head, left and right: ears, gills, a tuft. Horns don't.
    pub ears: [Loose; 2],
    /// Ears sit behind the face.
    pub ear_depth: f32,
    pub accessory: Accessory,
    pub arms: [Capsule; 2],
    /// The body as an ellipse.
    pub body: (f32, f32, f32, f32),
    pub hip: f32,
    pub chest: f32,
    /// Over each eye: centre, half width, half height.
    pub brows: [(f32, f32, f32, f32); 2],
}

const fn cap(base: (f32, f32), tip: (f32, f32), half: f32) -> Capsule {
    Capsule { base, tip, half }
}

/// The eight as the empty Bots page shows them, dressed.
#[rustfmt::skip]
mod cast {
    use super::{Accessory, Rig, cap};

    pub const KITTEN: Rig = Rig {
        head: (256., 196., 215., 165.), depth: 150., muzzle: (256., 252., 52., 0.22), neck: (268., 338.), pivot: (256., 312.),
        ears: [&[(cap((138., 118.), (110., 56.), 40.), 1.)], &[(cap((382., 118.), (412., 58.), 40.), 1.)]], ear_depth: 0.35,
        accessory: Accessory::Tail(cap((350., 318.), (352., 470.), 58.)),
        arms: [cap((92., 352.), (58., 408.), 34.), cap((424., 352.), (462., 408.), 34.)],
        body: (256., 415., 190., 110.), hip: 430., chest: 385.,
        brows: [(186., 152., 30., 12.), (326., 150., 30., 12.)],
    };
    pub const BUNNY: Rig = Rig {
        head: (258., 270., 160., 100.), depth: 120., muzzle: (250., 305., 40., 0.15), neck: (330., 365.), pivot: (256., 340.),
        ears: [&[(cap((168., 140.), (160., 25.), 40.), 1.)], &[(cap((300., 180.), (345., 85.), 48.), 1.), (cap((345., 88.), (395., 115.), 28.), 0.8)]], ear_depth: 0.35,
        accessory: Accessory::None,
        arms: [cap((115., 375.), (95., 420.), 30.), cap((397., 375.), (418., 420.), 30.)],
        body: (256., 420., 180., 100.), hip: 435., chest: 395.,
        brows: [(200., 232., 30., 10.), (305., 230., 30., 10.)],
    };
    pub const AXOLOTL: Rig = Rig {
        head: (256., 215., 190., 130.), depth: 140., muzzle: (256., 275., 50., 0.12), neck: (300., 345.), pivot: (256., 325.),
        ears: [&[(cap((120., 150.), (98., 100.), 22.), 0.7), (cap((80., 205.), (42., 198.), 30.), 1.), (cap((78., 272.), (52., 280.), 24.), 1.3)], &[(cap((392., 150.), (412., 105.), 22.), 0.7), (cap((432., 205.), (468., 198.), 30.), 1.), (cap((435., 270.), (460., 278.), 24.), 1.3)]], ear_depth: 0.35,
        accessory: Accessory::None,
        arms: [cap((100., 375.), (85., 420.), 30.), cap((412., 375.), (428., 420.), 30.)],
        body: (256., 415., 190., 100.), hip: 435., chest: 390.,
        brows: [(190., 185., 30., 10.), (325., 183., 30., 10.)],
    };
    pub const YETI: Rig = Rig {
        head: (256., 200., 195., 150.), depth: 150., muzzle: (256., 255., 50., 0.15), neck: (275., 340.), pivot: (256., 312.),
        ears: [&[(cap((262., 105.), (272., 42.), 75.), 1.)], &[]], ear_depth: 0.,
        accessory: Accessory::Tail(cap((335., 335.), (338., 440.), 50.)),
        arms: [cap((105., 360.), (95., 425.), 34.), cap((410., 360.), (420., 425.), 34.)],
        body: (256., 415., 190., 105.), hip: 430., chest: 385.,
        brows: [(192., 180., 34., 12.), (322., 180., 34., 12.)],
    };
    pub const FROG: Rig = Rig {
        head: (256., 180., 195., 150.), depth: 150., muzzle: (256., 200., 70., 0.12), neck: (285., 330.), pivot: (256., 312.),
        ears: [&[], &[]], ear_depth: 0.35,
        accessory: Accessory::None,
        arms: [cap((100., 345.), (75., 405.), 32.), cap((412., 345.), (438., 405.), 32.)],
        body: (256., 410., 185., 105.), hip: 430., chest: 385.,
        brows: [(173., 68., 34., 12.), (347., 70., 34., 12.)],
    };
    pub const BEAR: Rig = Rig {
        head: (255., 195., 200., 160.), depth: 150., muzzle: (250., 255., 50., 0.18), neck: (288., 338.), pivot: (255., 315.),
        ears: [&[(cap((128., 128.), (98., 70.), 44.), 1.)], &[(cap((382., 128.), (412., 70.), 44.), 1.)]], ear_depth: 0.35,
        accessory: Accessory::None,
        arms: [cap((88., 340.), (55., 405.), 34.), cap((423., 340.), (455., 405.), 34.)],
        body: (255., 415., 200., 105.), hip: 430., chest: 385.,
        brows: [(176., 150., 32., 12.), (334., 148., 32., 12.)],
    };
    pub const DRAGON: Rig = Rig {
        head: (256., 180., 200., 150.), depth: 150., muzzle: (256., 235., 60., 0.22), neck: (275., 312.), pivot: (256., 300.),
        ears: [&[], &[]], ear_depth: 0.35,
        accessory: Accessory::None,
        arms: [cap((105., 340.), (85., 400.), 34.), cap((405., 340.), (428., 400.), 34.)],
        body: (256., 410., 190., 105.), hip: 430., chest: 390.,
        brows: [(190., 135., 34., 10.), (328., 132., 34., 10.)],
    };
    pub const FOX: Rig = Rig {
        head: (256., 222., 205., 165.), depth: 150., muzzle: (256., 274., 62., 0.3), neck: (298., 346.), pivot: (256., 322.),
        ears: [&[(cap((152., 122.), (104., 34.), 46.), 1.)], &[(cap((360., 122.), (410., 34.), 46.), 1.)]], ear_depth: 0.35,
        accessory: Accessory::Hat { cx: 258., top: 25., half: 95., bottom: 125. },
        arms: [cap((142., 338.), (104., 408.), 34.), cap((370., 338.), (410., 408.), 34.)],
        body: (256., 420., 150., 105.), hip: 430., chest: 385.,
        brows: [(190., 166., 34., 14.), (322., 166., 34., 14.)],
    };
}
pub use cast::*;

/// Everyone who has a rig, by their names in the pictures' files.
pub const NAMES: [&str; 8] = [
    "kitten", "bunny", "axolotl", "yeti", "frog", "bear", "dragon", "fox",
];

/// A character's rig by its name.
pub fn rig(name: &str) -> Option<&'static Rig> {
    Some(match name {
        "kitten" => &KITTEN,
        "bunny" => &BUNNY,
        "axolotl" => &AXOLOTL,
        "yeti" => &YETI,
        "frog" => &FROG,
        "bear" => &BEAR,
        "dragon" => &DRAGON,
        "fox" => &FOX,
        _ => return None,
    })
}
