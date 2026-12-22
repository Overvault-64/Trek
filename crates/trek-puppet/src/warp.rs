//! The warp: where each point of the picture goes in a pose, and the picture drawn that way.
//!
//! A pose moves points forward. Drawing needs the way back, for every pixel: that is found on a
//! coarse grid, from where it was a frame ago, and read between the grid's nodes.

use std::f32::consts::FRAC_PI_2;
use std::ops::Range;
use std::sync::Arc;

use crate::eyes::{Eyes, Gaze, SIDE};
use crate::rig::{FEET, Rig, UNITS, loose, sstep};

/// Everything a character can do with its body. All zero is the picture as drawn.
///
/// Turns are in radians, lengths in a rig's units, the rest from 0 to 1 unless it says otherwise.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pose {
    /// The head turns: to its left and right, up and down, and tilts.
    pub yaw: f32,
    pub pitch: f32,
    pub roll: f32,
    /// The head shifts.
    pub hx: f32,
    pub hy: f32,
    /// Where the eyes look, -1 to 1: right and down are positive.
    pub gx: f32,
    pub gy: f32,
    /// The upper lids come down, the lower ones up.
    pub lid: f32,
    pub lid_lo: f32,
    /// Brows up, in units.
    pub brow: f32,
    /// Eyes wide.
    pub pop: f32,
    /// Cheeks up, as in a smile.
    pub cheek: f32,
    /// What hangs off the body, each moved by this much at its tip.
    pub ear: [(f32, f32); 2],
    pub acc: (f32, f32),
    pub arm: [(f32, f32); 2],
    /// The chest fills.
    pub breath: f32,
    /// Weight goes down through the legs; below zero it stretches.
    pub squash: f32,
    /// The hips go to one side, the feet stay.
    pub sway: f32,
    /// The body turns a little.
    pub byaw: f32,
    /// Off the floor. This one isn't drawn into the picture: see [`Puppet::px`].
    pub lift: f32,
    /// The whole of it leans, from the feet.
    pub lean: f32,
    /// The legs hang or reach.
    pub legs: f32,
}

impl Pose {
    /// The eyes as they are drawn: two poses with the same eyes show the same eyes.
    pub fn eyes(&self) -> [i32; 5] {
        self.gaze().steps()
    }

    pub(crate) fn gaze(&self) -> Gaze {
        Gaze {
            x: self.gx,
            y: self.gy,
            lid: self.lid,
            lower: self.lid_lo,
            cheek: self.cheek,
        }
    }
}

/// The order of a pixel's bytes. Alpha is last and the colours aren't multiplied by it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    Rgba,
    Bgra,
}

const TABLE_FROM: f32 = -300.;
const TABLE_LEN: usize = 1000;

/// One list of names for a point's shares and for the grid of them, kept side by side so that a
/// whole grid is moved many points at a time.
macro_rules! shares {
    ($($name:ident: $what:literal),* $(,)?) => {
        /// How much of each move a point of the picture takes.
        #[derive(Clone, Copy, Debug, Default)]
        pub(crate) struct Node {
            $(#[doc = $what] $name: f32),*
        }

        /// The grid's nodes, each share in a row of its own.
        #[derive(Default)]
        struct Nodes {
            $($name: Vec<f32>),*
        }

        impl Nodes {
            fn push(&mut self, node: Node) {
                $(self.$name.push(node.$name);)*
            }

            fn len(&self) -> usize {
                self.x.len()
            }

            fn at(&self, i: usize) -> Node {
                Node { $($name: self.$name[i]),* }
            }

            /// How far every node's point goes in `motion`, `px` pixels to a unit.
            fn moved(&self, skin: &Skin, motion: &Motion, px: f32, there: &mut [[f32; 2]]) {
                let n = there.len();
                $(let $name = &self.$name[..n];)*
                for (i, there) in there.iter_mut().enumerate() {
                    let (dx, dy) = skin.moved(&Node { $($name: $name[i]),* }, motion);
                    *there = [dx * px, dy * px];
                }
            }
        }
    };
}

shares! {
    x: "Where it is.",
    y: "",
    head: "All head is 1, all body 0.",
    depth: "How far it stands out of the face.",
    ear0: "",
    ear1: "",
    acc: "",
    arm0: "",
    arm1: "",
    turn: "How far a turn of the body takes it.",
    brow: "",
    cheek: "",
    pop_x: "",
    pop_y: "",
    legs: "",
    hips: "",
    squash: "How much of a squash it takes, and how far that has moved it by then.",
    squash_sum: "",
    breath: "The same for a breath.",
    breath_sum: "",
    widen: "How much a squash widens it.",
}

/// A pose, with its sines taken.
pub(crate) struct Motion {
    yaw: (f32, f32),
    pitch: (f32, f32),
    roll: (f32, f32),
    turn: f32,
    legs: f32,
    pose: Pose,
}

impl Motion {
    pub(crate) fn of(pose: &Pose) -> Self {
        // Legs hang as it rises and reach for the floor as it comes down; never through it.
        let legs = if pose.legs > 0. {
            pose.legs.min(pose.lift)
        } else {
            pose.legs.max(-0.5 * pose.lift)
        };
        Self {
            yaw: (pose.yaw.sin(), 1. - pose.yaw.cos()),
            pitch: (pose.pitch.sin(), 1. - pose.pitch.cos()),
            roll: (pose.roll.sin(), pose.roll.cos() - 1.),
            turn: pose.byaw.sin(),
            legs,
            pose: *pose,
        }
    }
}

/// A rig, ready to move points.
pub(crate) struct Skin {
    rig: Rig,
    /// Each eye's ball: middle and radius.
    balls: Vec<(f32, f32, f32)>,
    /// How much of a squash each height takes, and how far it has moved by then, from the feet up.
    squash: Vec<f32>,
    squash_sum: Vec<f32>,
    breath: Vec<f32>,
    breath_sum: Vec<f32>,
}

fn table(of: &[f32], y: f32) -> f32 {
    let at = (y - TABLE_FROM).clamp(0., TABLE_LEN as f32 - 1.001);
    let i = at as usize;
    of[i] + (of[i + 1] - of[i]) * (at - i as f32)
}

impl Skin {
    pub(crate) fn new(rig: &Rig, eyes: &Eyes) -> Self {
        let ys = || (0..TABLE_LEN).map(|i| TABLE_FROM + i as f32);
        // Legs and belly give; the head doesn't.
        let squash: Vec<f32> = ys()
            .map(|y| 0.10 + 0.90 * sstep(rig.neck.0 - 10., rig.hip, y))
            .collect();
        // The chest swells.
        let breath: Vec<f32> = ys()
            .map(|y| (-((y - rig.chest) / 55.).powi(2)).exp())
            .collect();
        let sum = |of: &[f32]| {
            let mut total = 0f64;
            let mut up: Vec<f64> = of
                .iter()
                .rev()
                .map(|v| {
                    total += *v as f64;
                    total
                })
                .collect();
            up.reverse();
            let at = (FEET - TABLE_FROM) as usize;
            let feet = up[at] + (up[at + 1] - up[at]) * (FEET - TABLE_FROM - at as f32) as f64;
            up.iter().map(|v| (v - feet) as f32).collect::<Vec<f32>>()
        };
        Self {
            rig: *rig,
            balls: eyes.balls(),
            squash_sum: sum(&squash),
            breath_sum: sum(&breath),
            squash,
            breath,
        }
    }

    pub(crate) fn rig(&self) -> &Rig {
        &self.rig
    }

    pub(crate) fn node(&self, x: f32, y: f32) -> Node {
        let r = &self.rig;
        let below = sstep(r.neck.0, r.neck.1, y);
        let round = |(cx, cy, rx, ry): (f32, f32, f32, f32)| {
            (FRAC_PI_2 * ((x - cx) / rx).hypot((y - cy) / ry).min(1.)).cos()
        };
        let (mx, my, mr, mh) = r.muzzle;
        let ((ear0, left), (ear1, right)) = (loose(r.ears[0], x, y), loose(r.ears[1], x, y));
        let depth = round(r.head)
            + mh * (-((x - mx).powi(2) + (y - my).powi(2)) / (2. * mr * mr)).exp()
            - r.ear_depth * (left + right);
        let brow: f32 = r
            .brows
            .iter()
            .map(|&(bx, by, bw, bh)| (-(((x - bx) / bw).powi(2) + ((y - by) / bh).powi(2))).exp())
            .sum();
        let (mut cheek, mut pop_x, mut pop_y) = (0., 0., 0.);
        for &(cx, cy, br) in &self.balls {
            let under = cy + 1.25 * br;
            cheek += 0.20
                * br
                * (-(((x - cx) / (1.5 * br)).powi(2) + ((y - under) / (0.85 * br)).powi(2))).exp();
            let wide = (-((x - cx).powi(2) + (y - cy).powi(2)) / (2. * (br * 1.25).powi(2))).exp();
            pop_x += (x - cx) * wide;
            pop_y += (y - cy) * wide;
        }
        Node {
            x,
            y,
            head: 1. - below,
            depth,
            ear0,
            ear1,
            acc: r.accessory.weight(x, y),
            arm0: r.arms[0].weight(x, y),
            arm1: r.arms[1].weight(x, y),
            turn: below * 90. * round(r.body),
            brow,
            cheek,
            pop_x,
            pop_y,
            legs: sstep(r.hip + 5., FEET - 12., y),
            hips: sstep(FEET, r.hip - 20., y),
            squash: table(&self.squash, y),
            squash_sum: table(&self.squash_sum, y),
            breath: table(&self.breath, y),
            breath_sum: table(&self.breath_sum, y),
            widen: sstep(FEET + 4., FEET - 70., y),
        }
    }

    /// How far the point at `n` goes, in units. The lift isn't in it.
    #[inline(always)]
    pub(crate) fn moved(&self, n: &Node, m: &Motion) -> (f32, f32) {
        let (r, p) = (&self.rig, &m.pose);
        // The head turns by its depth: its middle goes furthest.
        let mut dx = n.head * (r.depth * n.depth * m.yaw.0 - (n.x - r.head.0) * m.yaw.1);
        let mut dy = n.head * (r.depth * 0.85 * n.depth * m.pitch.0 - (n.y - r.head.1) * m.pitch.1);
        dy -= p.brow * n.brow + p.cheek * n.cheek;
        dx += p.pop * n.pop_x;
        dy += p.pop * n.pop_y;
        let (mut x, mut y) = (n.x + dx, n.y + dy);
        // It tilts about the neck and shifts.
        let (ax, ay) = (x - r.pivot.0, y - r.pivot.1);
        x += n.head * (ax * m.roll.1 - ay * m.roll.0 + p.hx);
        y += n.head * (ax * m.roll.0 + ay * m.roll.1 + p.hy);
        // What arrives late.
        x += n.ear0 * p.ear[0].0 + n.ear1 * p.ear[1].0 + n.acc * p.acc.0;
        y += n.ear0 * p.ear[0].1 + n.ear1 * p.ear[1].1 + n.acc * p.acc.1;
        x += n.arm0 * p.arm[0].0 + n.arm1 * p.arm[1].0;
        y += n.arm0 * p.arm[0].1 + n.arm1 * p.arm[1].1;
        // The body: a small turn of its own.
        x += n.turn * m.turn;
        // Weight through the legs, breath in the chest. A soft thing keeps its size: wider as it
        // gets shorter. A point that has already moved takes what its new height takes, near
        // enough: the heights below it change by its own share times how far it went.
        let went = y - n.y;
        let wider = 0.55 * p.squash * n.squash * n.widen + 0.45 * p.breath * n.breath;
        let lower = p.squash * (n.squash_sum - n.squash * went)
            - p.breath * (n.breath_sum - n.breath * went);
        x += (x - r.body.0) * wider;
        y += lower + m.legs * n.legs;
        // Weight over one foot: the hips go, the feet stay.
        x += p.sway * n.hips + p.lean * (FEET - y);
        (x - n.x, y - n.y)
    }
}

/// The source pixels around `at` and how much of each, for a pixel `width` source pixels wide
/// (Catmull-Rom). Nothing outside the picture.
fn taps(at: f32, width: f32) -> Vec<(usize, f32)> {
    let width = width.max(1.);
    let (first, last) = (
        (at - 2. * width).floor() as i32,
        (at + 2. * width).ceil() as i32,
    );
    let mut sum = 0.;
    let mut out = Vec::with_capacity((last - first).max(0) as usize);
    for i in first..last {
        let d = ((i as f32 + 0.5 - at) / width).abs();
        let w = if d < 1. {
            (1.5 * d - 2.5) * d * d + 1.
        } else if d < 2. {
            ((-0.5 * d + 2.5) * d - 4.) * d + 2.
        } else {
            continue;
        };
        sum += w;
        if (0..SIDE as i32).contains(&i) {
            out.push((i as usize, w));
        }
    }
    for (_, w) in &mut out {
        *w /= sum;
    }
    out
}

/// The drawn pixels that read any of the picture's pixels `from..to` along one side, and all
/// the picture's pixels those read.
fn reach(
    taps: &[Vec<(usize, f32)>],
    from: usize,
    to: usize,
) -> Option<(Range<usize>, Range<usize>)> {
    let hit = |t: &Vec<(usize, f32)>| t.iter().any(|&(s, _)| (from..to).contains(&s));
    let first = taps.iter().position(hit)?;
    let last = taps.iter().rposition(hit)? + 1;
    let read = taps[first..last].iter().flatten().map(|&(s, _)| s);
    Some((first..last, read.clone().min()?..read.max()? + 1))
}

/// A piece of the picture at its own size: colours times alpha, alpha from 0 to 1.
struct Piece {
    x0: usize,
    y0: usize,
    w: usize,
    h: usize,
    px: Vec<[f32; 4]>,
}

/// One eye's place in the picture and in what is drawn.
struct Spot {
    /// The picture around the eye, as far as a drawn pixel of the eye reads.
    around: Piece,
    /// The drawn pixels that show the ball, and those that show any of the eye: columns, rows.
    ball: (Range<usize>, Range<usize>),
    all: (Range<usize>, Range<usize>),
    /// The eye as drawn, its alpha, and the eye as it is now.
    open: Vec<[f32; 3]>,
    alpha: Vec<f32>,
    now: Vec<[f32; 3]>,
    /// Its lids were in the last one.
    lidded: bool,
}

fn add(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
        a[3] + (b[3] - a[3]) * t,
    ]
}

/// One character, at one size, drawn in any pose.
pub struct Puppet {
    skin: Arc<Skin>,
    eyes: Eyes,
    order: Order,
    /// Drawn pixels to a unit.
    px: f32,
    left: usize,
    top: usize,
    w: usize,
    h: usize,
    /// The grid: a node every `cell` drawn pixels.
    cell: usize,
    across: usize,
    down: usize,
    nodes: Nodes,
    /// How far each node's point goes, and which point comes to each node, in drawn pixels.
    there: Vec<[f32; 2]>,
    back: Vec<[f32; 2]>,
    /// The frame before, to guess the next from.
    before: Vec<[f32; 2]>,
    known: bool,
    /// The picture with its eyes as they are now, at the drawn size, a clear pixel around it.
    face: Vec<[f32; 4]>,
    /// Each row's pixels that aren't clear: from, to.
    inked: Vec<(usize, usize)>,
    columns: Vec<Vec<(usize, f32)>>,
    rows: Vec<Vec<(usize, f32)>>,
    spots: Vec<Spot>,
    gaze: Gaze,
    line: Vec<[f32; 4]>,
    edge: Vec<[f32; 2]>,
    /// The nodes whose way back is still off, while it is being found.
    off: Vec<usize>,
}

/// Room around the picture for what leans, sways and arrives late, in units.
const ROOM: (f32, f32, f32) = (40., 50., 8.);

impl Puppet {
    /// `still` is the picture as the app keeps it: 256 pixels a side, red first, alpha last and
    /// not multiplied in. `side` is how many pixels the picture's side is drawn at.
    pub fn new(rig: &Rig, still: &[u8], eyes: Eyes, side: u32, order: Order) -> Self {
        assert_eq!(
            still.len(),
            SIDE * SIDE * 4,
            "a picture of 256 by 256 pixels"
        );
        let side = side.max(8) as usize;
        let px = side as f32 / UNITS;
        // About eleven units between nodes: a brow, the smallest thing that moves by itself, is
        // some thirty wide.
        let cell = ((11. * px).round() as usize).clamp(3, 10);
        let whole = |n: usize| n.div_ceil(cell) * cell;
        let (left, top) = ((ROOM.0 * px).ceil() as usize, (ROOM.1 * px).ceil() as usize);
        let w = whole(left + side + (ROOM.0 * px).ceil() as usize);
        let h = whole(top + side + (ROOM.2 * px).ceil() as usize);
        let (across, down) = (w / cell + 1, h / cell + 1);
        let skin = Arc::new(Skin::new(rig, &eyes));
        let mut nodes = Nodes::default();
        for i in 0..across * down {
            let (x, y) = ((i % across * cell) as f32, (i / across * cell) as f32);
            nodes.push(skin.node((x - left as f32) / px, (y - top as f32) / px));
        }
        let width = SIDE as f32 / side as f32;
        let columns: Vec<_> = (0..w)
            .map(|x| taps((x as f32 + 0.5 - left as f32) * width, width))
            .collect();
        let rows: Vec<_> = (0..h)
            .map(|y| taps((y as f32 + 0.5 - top as f32) * width, width))
            .collect();
        let whole_picture = Piece {
            x0: 0,
            y0: 0,
            w: SIDE,
            h: SIDE,
            px: still
                .chunks_exact(4)
                .map(|p| {
                    let a = p[3] as f32 / 255.;
                    [p[0] as f32 * a, p[1] as f32 * a, p[2] as f32 * a, a]
                })
                .collect(),
        };
        let mut puppet = Self {
            skin,
            order,
            px,
            left,
            top,
            w,
            h,
            cell,
            across,
            down,
            nodes,
            there: vec![[0.; 2]; across * down],
            back: vec![[0.; 2]; across * down],
            before: vec![[0.; 2]; across * down],
            known: false,
            face: vec![[0.; 4]; (w + 2) * (h + 2)],
            inked: vec![],
            columns,
            rows,
            spots: vec![],
            gaze: Gaze::default(),
            line: vec![[0.; 4]; SIDE],
            edge: vec![[0.; 2]; across],
            off: vec![],
            eyes: Eyes::none(),
        };
        puppet.scale(&whole_picture, 0..w, 0..h);
        puppet.inked = puppet
            .face
            .chunks_exact(w + 2)
            .skip(1)
            .take(h)
            .map(|row| {
                let inked = |px: &[f32; 4]| px[3] != 0.;
                match row[1..=w].iter().position(inked) {
                    Some(first) => (
                        first,
                        row[1..=w].iter().rposition(inked).unwrap_or(first) + 1,
                    ),
                    None => (w, 0),
                }
            })
            .collect();
        for eye in eyes.eyes {
            let within = |taps: &[Vec<(usize, f32)>], at: usize, part: Range<usize>| {
                reach(taps, at + part.start, at + part.end)
            };
            let (Some((xs, read_x)), Some((ys, read_y))) = (
                within(&puppet.columns, eye.x0, 0..eye.w),
                within(&puppet.rows, eye.y0, 0..eye.h),
            ) else {
                continue;
            };
            let ball = (
                within(&puppet.columns, eye.x0, eye.ball.0.clone()).map_or(0..0, |r| r.0),
                within(&puppet.rows, eye.y0, eye.ball.1.clone()).map_or(0..0, |r| r.0),
            );
            let around = Piece {
                x0: read_x.start,
                y0: read_y.start,
                w: read_x.len(),
                h: read_y.len(),
                px: read_y
                    .flat_map(|y| {
                        whole_picture.px[y * SIDE + read_x.start..y * SIDE + read_x.end]
                            .iter()
                            .copied()
                    })
                    .collect(),
            };
            let (ex, ey, ew) = (eye.x0, eye.y0, eye.w);
            let own: Vec<usize> = (0..eye.h)
                .flat_map(|y| (0..ew).map(move |x| (ey + y) * SIDE + ex + x))
                .collect();
            let open: Vec<[f32; 3]> = own
                .iter()
                .map(|i| {
                    [
                        still[i * 4] as f32,
                        still[i * 4 + 1] as f32,
                        still[i * 4 + 2] as f32,
                    ]
                })
                .collect();
            puppet.spots.push(Spot {
                around,
                ball,
                all: (xs, ys),
                now: open.clone(),
                open,
                alpha: own.iter().map(|i| still[i * 4 + 3] as f32 / 255.).collect(),
                lidded: false,
            });
            puppet.eyes.eyes.push(eye);
        }
        puppet
    }

    /// The size of what [`Puppet::draw`] fills, in pixels.
    pub fn size(&self) -> (u32, u32) {
        (self.w as u32, self.h as u32)
    }

    /// Where the picture's own corner is in that.
    pub fn corner(&self) -> (u32, u32) {
        (self.left as u32, self.top as u32)
    }

    /// Pixels to a unit: a pose's lift times this is how far up to put what was drawn.
    pub fn px(&self) -> f32 {
        self.px
    }

    /// The memory this holds, in bytes.
    pub fn bytes(&self) -> usize {
        self.nodes.len() * (size_of::<Node>() + 3 * 8)
            + self.face.len() * 16
            + self
                .spots
                .iter()
                .map(|s| s.around.px.len() * 16 + s.open.len() * 28)
                .sum::<usize>()
            + (self
                .columns
                .iter()
                .chain(&self.rows)
                .map(Vec::len)
                .sum::<usize>())
                * 16
    }

    pub(crate) fn skin(&self) -> Arc<Skin> {
        self.skin.clone()
    }

    /// `from`, brought to the drawn size, into those columns and rows of the face.
    fn scale(&mut self, from: &Piece, xs: Range<usize>, ys: Range<usize>) {
        let wide = self.w + 2;
        for y in ys {
            // Down the columns first, then along the row.
            let line = &mut self.line[..from.w];
            line.fill([0.; 4]);
            for &(sy, weight) in &self.rows[y] {
                let Some(sy) = sy.checked_sub(from.y0).filter(|sy| *sy < from.h) else {
                    continue;
                };
                for (to, px) in line
                    .iter_mut()
                    .zip(&from.px[sy * from.w..(sy + 1) * from.w])
                {
                    for (t, f) in to.iter_mut().zip(px) {
                        *t += f * weight;
                    }
                }
            }
            for x in xs.clone() {
                let mut sum = [0f32; 4];
                for &(sx, weight) in &self.columns[x] {
                    let Some(px) = sx.checked_sub(from.x0).and_then(|sx| line.get(sx)) else {
                        continue;
                    };
                    for (s, f) in sum.iter_mut().zip(px) {
                        *s += f * weight;
                    }
                }
                // All but clear is clear and all but solid is solid: most pixels are one of the
                // two, and drawing knows them at once.
                self.face[(y + 1) * wide + x + 1] = if sum[3] < 1. / 512. {
                    [0.; 4]
                } else if sum[3] > 1. - 1. / 1024. {
                    [sum[0], sum[1], sum[2], 1.]
                } else {
                    sum
                };
            }
        }
    }

    /// The eyes as `gaze` has them, into the face.
    fn look(&mut self, gaze: Gaze) {
        let gaze = Gaze::of(gaze.steps());
        if gaze == self.gaze {
            return;
        }
        self.gaze = gaze;
        let lidded = gaze.lid > 0. || gaze.lower > 0.;
        let (mut spots, eyes) = (
            std::mem::take(&mut self.spots),
            std::mem::take(&mut self.eyes.eyes),
        );
        for (spot, eye) in spots.iter_mut().zip(&eyes) {
            // A look moves the ball and nothing else; lids go over all of the eye, and so does
            // taking them off again.
            let (part, drawn) = if lidded || spot.lidded {
                ((0..eye.w, 0..eye.h), spot.all.clone())
            } else {
                (eye.ball.clone(), spot.ball.clone())
            };
            spot.lidded = lidded;
            eye.draw(gaze, &spot.open, &mut spot.now, part.clone());
            let around = &mut spot.around;
            for y in part.1 {
                let to = (eye.y0 + y - around.y0) * around.w + eye.x0 - around.x0;
                let row = y * eye.w + part.0.start..y * eye.w + part.0.end;
                let colours = spot.now[row.clone()].iter().zip(&spot.alpha[row]);
                let into = &mut around.px[to + part.0.start..to + part.0.end];
                for (px, (rgb, a)) in into.iter_mut().zip(colours) {
                    *px = [rgb[0] * a, rgb[1] * a, rgb[2] * a, *a];
                }
            }
            self.scale(around, drawn.0, drawn.1);
        }
        (self.spots, self.eyes.eyes) = (spots, eyes);
    }

    /// `there` read between its nodes at a place given in cells, and how it changes from there:
    /// along a row, then down a column, each for one cell.
    #[inline(always)]
    fn went(&self, x: f32, y: f32) -> ([f32; 2], [f32; 2], [f32; 2]) {
        let x = x.clamp(0., self.across as f32 - 1.001);
        let y = y.clamp(0., self.down as f32 - 1.001);
        let (cx, cy) = (x as usize, y as usize);
        let (tx, ty) = (x - cx as f32, y - cy as f32);
        let i = cy * self.across + cx;
        let (upper, lower) = (&self.there[i..i + 2], &self.there[i + self.across..][..2]);
        let (a, b, c, d) = (upper[0], upper[1], lower[0], lower[1]);
        let top = [a[0] + (b[0] - a[0]) * tx, a[1] + (b[1] - a[1]) * tx];
        let low = [c[0] + (d[0] - c[0]) * tx, c[1] + (d[1] - c[1]) * tx];
        let along = [
            (b[0] - a[0]) + ((d[0] - c[0]) - (b[0] - a[0])) * ty,
            (b[1] - a[1]) + ((d[1] - c[1]) - (b[1] - a[1])) * ty,
        ];
        (
            [
                top[0] + (low[0] - top[0]) * ty,
                top[1] + (low[1] - top[1]) * ty,
            ],
            along,
            [low[0] - top[0], low[1] - top[1]],
        )
    }

    /// Which point of the picture comes to each node in `pose`.
    fn find(&mut self, pose: &Pose) {
        self.nodes
            .moved(&self.skin, &Motion::of(pose), self.px, &mut self.there);
        // Start from where it was heading; the first time, from each node's own move.
        let known = std::mem::replace(&mut self.known, true);
        for (i, (back, before)) in self.back.iter_mut().zip(&mut self.before).enumerate() {
            let guess = if known {
                [2. * back[0] - before[0], 2. * back[1] - before[1]]
            } else {
                [-self.there[i][0], -self.there[i][1]]
            };
            *before = *back;
            *back = guess;
        }
        // The point that comes to a node is the node less how far that point goes. A round
        // corrects each guess by how far off it lands, allowing for how the going changes nearby:
        // a guess a tenth of a pixel off is right after its round, and a pose close to the last
        // one takes one round. Only the nodes still off go round again.
        let mut off = std::mem::take(&mut self.off);
        off.clear();
        for i in 0..self.back.len() {
            if self.correct(i, 1.) >= 0.1 {
                off.push(i);
            }
        }
        for round in 1..16 {
            if off.is_empty() {
                break;
            }
            // Where the going has a crease a correction can step from side to side of it for
            // ever, so later rounds take half of it.
            let careful = if round < 3 { 1. } else { 0.5 };
            off.retain(|&i| self.correct(i, careful) >= 0.1);
        }
        self.off = off;
        if !known {
            // It wasn't heading anywhere yet.
            self.before.copy_from_slice(&self.back);
        }
    }

    /// One node's way back, corrected by `careful` of how far off it lands; and how far that was,
    /// in pixels. Past the grid's edge the going is taken to stay as it is at the edge.
    #[inline(always)]
    fn correct(&mut self, i: usize, careful: f32) -> f32 {
        let per_cell = 1. / self.cell as f32;
        let [ux, uy] = self.back[i];
        let x = (i % self.across) as f32 + ux * per_cell;
        let y = (i / self.across) as f32 + uy * per_cell;
        let (there, along, down) = self.went(x, y);
        let (off_x, off_y) = (ux + there[0], uy + there[1]);
        let (a, b) = (1. + along[0] * per_cell, down[0] * per_cell);
        let (c, d) = (along[1] * per_cell, 1. + down[1] * per_cell);
        let det = a * d - b * c;
        let inside =
            x >= 0. && x <= self.across as f32 - 1. && y >= 0. && y <= self.down as f32 - 1.;
        self.back[i] = if inside && det > 0.25 {
            let step = careful / det;
            [
                ux - (d * off_x - b * off_y) * step,
                uy - (a * off_y - c * off_x) * step,
            ]
        } else {
            [-there[0], -there[1]]
        };
        off_x.abs().max(off_y.abs())
    }

    /// Forget where it was: the next pose is found from nothing, as the first was.
    pub fn forget(&mut self) {
        self.known = false;
    }

    #[inline(always)]
    fn put(&self, px: [f32; 4], out: &mut [u8]) {
        let a = px[3].clamp(0., 1.);
        if a > 1. / 512. {
            let k = 1. / a;
            let c = |v: f32| (v * k + 0.5).clamp(0., 255.) as u8;
            let (r, g, b) = (c(px[0]), c(px[1]), c(px[2]));
            let colours = match self.order {
                Order::Rgba => [r, g, b, (a * 255. + 0.5) as u8],
                Order::Bgra => [b, g, r, (a * 255. + 0.5) as u8],
            };
            out.copy_from_slice(&colours);
        } else {
            out.fill(0);
        }
    }

    /// The picture as drawn, with nothing moved: what to show when nothing may move.
    pub fn still(&mut self, out: &mut [u8]) {
        assert_eq!(out.len(), self.w * self.h * 4);
        self.look(Gaze::default());
        let wide = self.w + 2;
        for (y, row) in out.chunks_exact_mut(self.w * 4).enumerate() {
            let from = &self.face[(y + 1) * wide + 1..];
            for (to, px) in row.chunks_exact_mut(4).zip(from) {
                self.put(*px, to);
            }
        }
    }

    /// How far apart two poses are where they differ most, in pixels of the picture as drawn:
    /// under a tenth of one nobody can tell their pictures apart. Eyes and lids don't count
    /// (they are [`Pose::eyes`]), nor how high it is off the floor.
    pub fn apart(&self, a: &Pose, b: &Pose) -> f32 {
        let (a, b) = (Motion::of(a), Motion::of(b));
        // Every third node each way: nothing that moves is narrower than that.
        let mut most = 0f32;
        for row in (0..self.nodes.len() / self.across).step_by(3) {
            for column in (0..self.across).step_by(3) {
                let node = self.nodes.at(row * self.across + column);
                let (p, q) = (self.skin.moved(&node, &a), self.skin.moved(&node, &b));
                most = most.max((p.0 - q.0).abs()).max((p.1 - q.1).abs());
            }
        }
        most * self.px
    }

    /// The character in `pose`, into `out`: four bytes a pixel, rows of [`Puppet::size`].
    pub fn draw(&mut self, pose: &Pose, out: &mut [u8]) {
        assert_eq!(out.len(), self.w * self.h * 4);
        self.look(pose.gaze());
        self.find(pose);
        self.paint(out, false);
    }

    /// Only the eyes anew. `out` holds what [`Puppet::draw`] drew last, and keeps it but for
    /// where the eyes show: they become `pose`'s. A blink costs a small part of a whole picture.
    pub fn draw_eyes(&mut self, pose: &Pose, out: &mut [u8]) {
        assert_eq!(out.len(), self.w * self.h * 4);
        self.look(pose.gaze());
        self.paint(out, true);
    }

    /// The face into `out` by the way back last found: all of it, or only what shows the eyes.
    fn paint(&mut self, out: &mut [u8], eyes_only: bool) {
        // Where the eyes are in the face, a pixel wider: a drawn pixel reads its neighbours.
        let eyes: Vec<[usize; 4]> = self
            .spots
            .iter()
            .filter(|_| eyes_only)
            .map(|s| {
                [
                    s.all.0.start.saturating_sub(1),
                    s.all.0.end + 1,
                    s.all.1.start.saturating_sub(1),
                    s.all.1.end + 1,
                ]
            })
            .collect();
        let (w, h, wide, cell) = (self.w, self.h, self.w + 2, self.cell);
        let (most_x, most_y) = (w as f32 + 0.999, h as f32 + 0.999);
        let per_cell = 1. / cell as f32;
        let mut edge = std::mem::take(&mut self.edge);
        for (y, row) in out.chunks_exact_mut(w * 4).enumerate() {
            // The way back along this row of pixels, at each node above and below it.
            let cy = y / cell;
            let ty = (y as f32 + 0.5 - (cy * cell) as f32) * per_cell;
            let above = &self.back[cy * self.across..(cy + 1) * self.across];
            let below = &self.back[(cy + 1) * self.across..(cy + 2) * self.across];
            let (mut least, mut most) = ([f32::MAX; 2], [f32::MIN; 2]);
            for (e, (a, b)) in edge.iter_mut().zip(above.iter().zip(below)) {
                *e = [a[0] + (b[0] - a[0]) * ty, a[1] + (b[1] - a[1]) * ty];
                least = [least[0].min(e[0]), least[1].min(e[1])];
                most = [most[0].max(e[0]), most[1].max(e[1])];
            }
            // The rows of the picture this row can come from, and so which of its pixels can
            // show anything at all: the rest is clear without a look.
            let rows = (y as f32 + least[1]).floor().max(0.) as usize
                ..(((y as f32 + most[1]).floor() + 2.).max(0.) as usize).min(h);
            if eyes_only && !eyes.iter().any(|e| rows.start < e[3] && e[2] < rows.end) {
                continue;
            }
            let inked = self.inked[rows.start.min(rows.end)..rows.end]
                .iter()
                .fold((w, 0), |all, row| (all.0.min(row.0), all.1.max(row.1)));
            let from = ((inked.0 as f32 - 1. - most[0]).floor().max(0.) as usize).min(w) / cell;
            let to = ((inked.1 as f32 + 1. - least[0]).ceil().max(0.) as usize)
                .min(w)
                .div_ceil(cell);
            if from >= to {
                row.fill(0);
                continue;
            }
            row[..from * cell * 4].fill(0);
            row[to * cell * 4..].fill(0);
            let fy = y as f32 + 1.;
            let cells = row[from * cell * 4..to * cell * 4].chunks_exact_mut(cell * 4);
            for (cx, cells) in (from..to).zip(cells) {
                let (l, r) = (edge[cx], edge[cx + 1]);
                if eyes_only {
                    // The columns of the face this cell can come from.
                    let first = (cx * cell) as f32 + l[0].min(r[0]) - 1.;
                    let last = ((cx + 1) * cell) as f32 + l[0].max(r[0]) + 2.;
                    if !eyes
                        .iter()
                        .any(|e| first < e[1] as f32 && (e[0] as f32) < last)
                    {
                        continue;
                    }
                }
                let step = [(r[0] - l[0]) * per_cell, (r[1] - l[1]) * per_cell];
                let start = [(cx * cell) as f32 + 1. + l[0], fy + l[1]];
                for (k, to) in cells.chunks_exact_mut(4).enumerate() {
                    let t = k as f32 + 0.5;
                    let sx = (start[0] + k as f32 + step[0] * t).clamp(0., most_x);
                    let sy = (start[1] + step[1] * t).clamp(0., most_y);
                    let (x0, y0) = (sx as usize, sy as usize);
                    let four = &self.face[y0 * wide + x0..][..wide + 2];
                    let (a, b, c, d) = (four[0], four[1], four[wide], four[wide + 1]);
                    let alpha = a[3] + b[3] + c[3] + d[3];
                    if alpha == 0. {
                        to.fill(0);
                        continue;
                    }
                    let tx = sx - x0 as f32;
                    let px = add(add(a, b, tx), add(c, d, tx), sy - y0 as f32);
                    // Four solid pixels make a solid one.
                    if alpha == 4. {
                        let c = [px[0] + 0.5, px[1] + 0.5, px[2] + 0.5];
                        to.copy_from_slice(&match self.order {
                            Order::Rgba => [c[0] as u8, c[1] as u8, c[2] as u8, 255],
                            Order::Bgra => [c[2] as u8, c[1] as u8, c[0] as u8, 255],
                        });
                    } else {
                        self.put(px, to);
                    }
                }
            }
        }
        self.edge = edge;
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::rig::{FOX, KITTEN, NAMES, rig};

    /// A round body with a pattern on it, so that a move shows.
    pub(crate) fn picture() -> Vec<u8> {
        let mut out = vec![0u8; SIDE * SIDE * 4];
        for (i, px) in out.chunks_exact_mut(4).enumerate() {
            let (x, y) = ((i % SIDE) as f32, (i / SIDE) as f32);
            let edge = 1. - ((x - 128.) / 95.).hypot((y - 140.) / 112.);
            let a = (edge * 40.).clamp(0., 1.);
            px.copy_from_slice(&[
                (128. + 100. * (x * 0.21).sin()) as u8,
                (128. + 100. * (y * 0.17).cos()) as u8,
                (x + y) as u8 / 2 + 60,
                (a * 255.) as u8,
            ]);
        }
        out
    }

    pub(crate) fn puppet(rig: &Rig, side: u32) -> Puppet {
        let eyes = Eyes::from_bytes(&crate::eyes::tests::baked()).unwrap();
        Puppet::new(rig, &picture(), eyes, side, Order::Rgba)
    }

    fn drawn(puppet: &mut Puppet, pose: &Pose) -> Vec<u8> {
        let mut out = vec![7; puppet.w * puppet.h * 4];
        puppet.draw(pose, &mut out);
        out
    }

    fn strong() -> Pose {
        Pose {
            yaw: 0.28,
            pitch: -0.2,
            roll: 0.05,
            hx: 10.,
            hy: -4.,
            brow: 6.,
            pop: 0.1,
            cheek: 1.,
            ear: [(8., -5.), (-6., 9.)],
            acc: (9., 4.),
            arm: [(5., 6.), (-5., 4.)],
            breath: 0.1,
            squash: 0.19,
            sway: 6.,
            byaw: 0.09,
            lean: 0.03,
            ..Pose::default()
        }
    }

    #[test]
    fn nothing_moved_is_the_picture_itself() {
        let all = NAMES.iter().map(|name| (rig(name).unwrap(), 164));
        for (rig, side) in [(&FOX, 124), (&KITTEN, 204), (&FOX, 330)]
            .into_iter()
            .chain(all)
        {
            let mut puppet = puppet(rig, side);
            let mut still = vec![0; puppet.w * puppet.h * 4];
            puppet.still(&mut still);
            assert!(
                still.chunks_exact(4).filter(|px| px[3] == 255).count()
                    > (side * side / 4) as usize
            );
            assert_eq!(drawn(&mut puppet, &Pose::default()), still, "at {side}");
            // And again after it has been somewhere else.
            drawn(&mut puppet, &strong());
            drawn(
                &mut puppet,
                &Pose {
                    gx: 0.7,
                    lid: 0.5,
                    ..strong()
                },
            );
            assert_eq!(
                drawn(&mut puppet, &Pose::default()),
                still,
                "back at {side}"
            );
        }
    }

    #[test]
    fn the_picture_sits_at_its_corner_with_room_around_it() {
        let mut puppet = puppet(&FOX, 204);
        let (w, h) = puppet.size();
        let (left, top) = puppet.corner();
        assert!(left >= 16 && top >= 20 && w >= left + 204 + 16 && h >= top + 204 + 3);
        let mut still = vec![0; (w * h * 4) as usize];
        puppet.still(&mut still);
        let alpha = |x: u32, y: u32| still[((y * w + x) * 4 + 3) as usize];
        // The body's middle is at (128, 140) of 256.
        assert_eq!(alpha(left + 102, top + 112), 255);
        assert_eq!(alpha(left / 2, top / 2), 0);
    }

    #[test]
    fn the_bytes_come_in_the_order_asked_for() {
        let eyes = || Eyes::from_bytes(&crate::eyes::tests::baked()).unwrap();
        let mut red_first = Puppet::new(&FOX, &picture(), eyes(), 124, Order::Rgba);
        let mut blue_first = Puppet::new(&FOX, &picture(), eyes(), 124, Order::Bgra);
        let (a, b) = (
            drawn(&mut red_first, &strong()),
            drawn(&mut blue_first, &strong()),
        );
        assert!(a.chunks_exact(4).any(|px| px[0] != px[2]));
        for (a, b) in a.chunks_exact(4).zip(b.chunks_exact(4)) {
            assert_eq!([a[2], a[1], a[0], a[3]], [b[0], b[1], b[2], b[3]]);
        }
    }

    #[test]
    fn the_way_back_leads_to_where_a_point_went() {
        /// How far off each node's way back is, in the grid's own reading of the pose: back and
        /// there again should be the node itself. With where that is, in units.
        fn off(puppet: &Puppet) -> Vec<(f32, (f32, f32))> {
            let cell = puppet.cell as f32;
            let unit = |v: f32, edge: usize| (v * cell - edge as f32) / puppet.px;
            let mut all = vec![];
            for (i, back) in puppet.back.iter().enumerate() {
                let (x, y) = ((i % puppet.across) as f32, (i / puppet.across) as f32);
                let from = (x + back[0] / cell, y + back[1] / cell);
                // At the grid's edge and past it there is no picture and nothing to be right
                // about.
                let inside = |v: f32, nodes: usize| (1. ..nodes as f32 - 2.).contains(&v);
                if inside(from.0, puppet.across) && inside(from.1, puppet.down) {
                    let (there, ..) = puppet.went(from.0, from.1);
                    let off = (back[0] + there[0]).abs().max((back[1] + there[1]).abs());
                    all.push((off, (unit(from.0, puppet.left), unit(from.1, puppet.top))));
                }
            }
            all
        }
        for side in [124, 204] {
            let mut puppet = puppet(&KITTEN, side);
            // Head, body and weight all at once: from nothing, a frame later, then after a jump.
            let whole = Pose {
                ear: [(0., 0.); 2],
                acc: (0., 0.),
                arm: [(0., 0.); 2],
                ..strong()
            };
            let later = Pose {
                yaw: 0.26,
                squash: 0.15,
                sway: 5.,
                ..whole
            };
            let jump = Pose {
                yaw: -0.28,
                roll: -0.04,
                squash: -0.11,
                ..whole
            };
            for (n, pose) in [whole, later, jump].into_iter().enumerate() {
                drawn(&mut puppet, &pose);
                for (off, at) in off(&puppet) {
                    assert!(
                        off < 0.1,
                        "{off} of a pixel off at {side}, pose {n}, near {at:?}"
                    );
                }
                // And close to where the pose itself, not read off the grid, puts that point.
                let motion = Motion::of(&pose);
                let mut worst = 0f32;
                for (i, back) in puppet.back.iter().enumerate() {
                    let node = (
                        (i % puppet.across * puppet.cell) as f32,
                        (i / puppet.across * puppet.cell) as f32,
                    );
                    let from = (node.0 + back[0], node.1 + back[1]);
                    // Only where there is picture.
                    let unit = |v: f32, edge: usize| (v - edge as f32) / puppet.px;
                    let (x, y) = (unit(from.0, puppet.left), unit(from.1, puppet.top));
                    if !(30. ..480.).contains(&x) || !(10. ..500.).contains(&y) {
                        continue;
                    }
                    let (dx, dy) = puppet.skin.moved(&puppet.skin.node(x, y), &motion);
                    let lands = (from.0 + dx * puppet.px, from.1 + dy * puppet.px);
                    worst = worst
                        .max((lands.0 - node.0).abs())
                        .max((lands.1 - node.1).abs());
                }
                // A brow or a cheek is two or three nodes wide, and read between them it is a
                // little flat. The worst seen is 0.7 of a pixel, a third of a point on a 2x
                // screen. The grid stays where it is, so the miss changes smoothly with the pose
                // and never flickers: a brow goes a little less far, and that is all one sees.
                assert!(worst < 1., "{worst} of a pixel off at {side}");
            }
            // Ears thrown far while the head is turned hard can fold over the head's edge, and a
            // fold has no one way back. It stays a matter of a few nodes and under a pixel.
            drawn(&mut puppet, &strong());
            let all = off(&puppet);
            let far: Vec<_> = all.iter().filter(|(off, _)| *off >= 0.1).collect();
            assert!(
                far.len() * 100 < all.len(),
                "{} of {} nodes: {far:?}",
                far.len(),
                all.len()
            );
            assert!(far.iter().all(|(off, _)| *off < 1.), "{far:?}");
        }
    }

    #[test]
    fn weight_goes_through_the_legs_and_the_head_keeps_its_shape() {
        let puppet = puppet(&FOX, 204);
        let skin = &puppet.skin;
        let tall = |from: f32, to: f32, pose: &Pose| {
            let m = Motion::of(pose);
            let y = |y: f32| y + skin.moved(&skin.node(256., y), &m).1;
            y(to) - y(from)
        };
        let down = Pose {
            squash: 0.19,
            ..Pose::default()
        };
        let head = tall(100., 250., &down) / 150.;
        let legs = tall(FOX.hip, FEET, &down) / (FEET - FOX.hip);
        assert!(head > 0.97, "the head is {head} of its height");
        assert!(legs < 0.85, "the legs are {legs} of theirs");
        // A breath lifts the shoulders and leaves the legs alone.
        let breath = Pose {
            breath: 0.1,
            ..Pose::default()
        };
        assert!(tall(300., 425., &breath) > 125. + 6.);
        assert!((tall(470., FEET, &breath) - (FEET - 470.)).abs() < 0.3);
    }

    #[test]
    fn the_feet_stay_where_they_are() {
        let poses = [
            Pose {
                squash: 0.19,
                ..Pose::default()
            },
            Pose {
                squash: -0.11,
                ..Pose::default()
            },
            Pose {
                breath: 0.1,
                ..Pose::default()
            },
            Pose {
                sway: 8.,
                ..Pose::default()
            },
            Pose {
                lean: 0.035,
                ..Pose::default()
            },
            Pose {
                yaw: 0.3,
                pitch: 0.2,
                roll: 0.05,
                hx: 11.,
                hy: 5.,
                ..Pose::default()
            },
        ];
        for name in NAMES {
            let puppet = puppet(rig(name).unwrap(), 204);
            let skin = &puppet.skin;
            for pose in &poses {
                let m = Motion::of(pose);
                for x in [150., 200., 256., 310., 360.] {
                    let (dx, dy) = skin.moved(&skin.node(x, FEET), &m);
                    assert!(
                        dx.abs() < 0.25 && dy.abs() < 0.01,
                        "{pose:?} moves a foot of the {name} by ({dx}, {dy})"
                    );
                }
            }
        }
    }

    #[test]
    fn a_look_changes_the_eyes_and_nothing_else() {
        let mut puppet = puppet(&FOX, 204);
        let still = drawn(&mut puppet, &Pose::default());
        let aside = drawn(
            &mut puppet,
            &Pose {
                gx: 0.8,
                gy: -0.3,
                ..Pose::default()
            },
        );
        let (w, px) = (puppet.w, 204. / 256.);
        let mut changed = 0;
        for (i, (a, b)) in still.chunks_exact(4).zip(aside.chunks_exact(4)).enumerate() {
            if a != b {
                changed += 1;
                let (x, y) = (
                    (i % w) as f32 - puppet.left as f32,
                    (i / w) as f32 - puppet.top as f32,
                );
                let inside = |x0: f32| (x0 * px - 3. ..(x0 + 40.) * px + 3.).contains(&x);
                assert!(inside(70.) || inside(140.), "column {x} changed");
                assert!(
                    (86. * px - 3. ..126. * px + 3.).contains(&y),
                    "row {y} changed"
                );
            }
        }
        assert!(changed > 100, "only {changed} pixels changed");
        assert_eq!(drawn(&mut puppet, &Pose::default()), still);
    }

    #[test]
    fn the_eyes_drawn_alone_are_what_a_whole_picture_would_show() {
        for (rig, side) in [(&FOX, 124), (&KITTEN, 204)] {
            let mut puppet = puppet(rig, side);
            let turned = Pose {
                gx: 0.2,
                ..strong()
            };
            let mut out = drawn(&mut puppet, &turned);
            let before = out.clone();
            let blinking = Pose {
                gx: -0.6,
                gy: 0.3,
                lid: 0.7,
                ..turned
            };
            puppet.draw_eyes(&blinking, &mut out);
            assert_ne!(out, before);
            // All of it by the same way back.
            let mut whole = vec![7; out.len()];
            puppet.paint(&mut whole, false);
            assert!(
                out == whole,
                "the eyes alone differ from the whole at {side}"
            );
            // And open again is where it began.
            puppet.draw_eyes(&turned, &mut out);
            assert!(out == before, "it doesn't come back at {side}");
        }
    }

    #[test]
    fn poses_are_as_far_apart_as_their_pictures() {
        let small = puppet(&FOX, 204);
        let rest = Pose::default();
        assert_eq!(small.apart(&rest, &rest), 0.);
        // Eyes, lids and how high it is aren't the picture's own.
        let looking = Pose {
            gx: 0.8,
            lid: 1.,
            lift: 40.,
            ..rest
        };
        assert_eq!(small.apart(&rest, &looking), 0.);
        // A hair of breath is under a tenth of a pixel; a turned head is pixels.
        let hair = Pose {
            breath: 0.001,
            ..rest
        };
        assert!(small.apart(&rest, &hair) < 0.1);
        let turned = Pose { yaw: 0.25, ..rest };
        let far = small.apart(&rest, &turned);
        assert!(far > 2., "{far}");
        // Twice the size, twice as far.
        let twice = puppet(&FOX, 408).apart(&rest, &turned);
        assert!((twice / far - 2.).abs() < 0.2, "{twice} and {far}");
        // An ear thrown back counts, narrow as it is.
        let ear = Pose {
            ear: [(6., 0.), (0., 0.)],
            ..rest
        };
        assert!(small.apart(&rest, &ear) > 1.);
    }
}
