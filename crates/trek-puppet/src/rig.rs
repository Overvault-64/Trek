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
    pub ears: [Capsule; 2],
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

pub const FOX: Rig = Rig {
    head: (256., 222., 205., 165.),
    depth: 150.,
    muzzle: (256., 274., 62., 0.30),
    neck: (298., 346.),
    pivot: (256., 322.),
    ears: [
        Capsule {
            base: (152., 122.),
            tip: (104., 34.),
            half: 46.,
        },
        Capsule {
            base: (360., 122.),
            tip: (410., 34.),
            half: 46.,
        },
    ],
    ear_depth: 0.35,
    accessory: Accessory::Hat {
        cx: 258.,
        top: 25.,
        half: 95.,
        bottom: 125.,
    },
    arms: [
        Capsule {
            base: (142., 338.),
            tip: (104., 408.),
            half: 34.,
        },
        Capsule {
            base: (370., 338.),
            tip: (410., 408.),
            half: 34.,
        },
    ],
    body: (256., 420., 150., 105.),
    hip: 430.,
    chest: 385.,
    brows: [(190., 166., 34., 14.), (322., 166., 34., 14.)],
};

pub const KITTEN: Rig = Rig {
    head: (256., 196., 215., 165.),
    depth: 150.,
    muzzle: (256., 252., 52., 0.22),
    neck: (268., 338.),
    pivot: (256., 312.),
    ears: [
        Capsule {
            base: (138., 118.),
            tip: (110., 56.),
            half: 40.,
        },
        Capsule {
            base: (382., 118.),
            tip: (412., 58.),
            half: 40.,
        },
    ],
    ear_depth: 0.35,
    accessory: Accessory::Tail(Capsule {
        base: (350., 318.),
        tip: (352., 470.),
        half: 58.,
    }),
    arms: [
        Capsule {
            base: (92., 352.),
            tip: (58., 408.),
            half: 34.,
        },
        Capsule {
            base: (424., 352.),
            tip: (462., 408.),
            half: 34.,
        },
    ],
    body: (256., 415., 190., 110.),
    hip: 430.,
    chest: 385.,
    brows: [(186., 152., 30., 12.), (326., 150., 30., 12.)],
};
