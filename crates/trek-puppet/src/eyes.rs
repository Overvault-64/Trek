//! A character's eyes, as found in its open and shut pictures and baked for the app
//! (`script/bots/`): where the ball and the iris are, the white behind the iris, and the lids.
//! Everything here is in the app's own picture, 256 pixels a side.

use std::ops::Range;

/// The side of the picture the eyes were baked for.
pub(crate) const SIDE: usize = 256;

#[derive(Debug, PartialEq)]
pub enum EyeError {
    /// Not baked eyes, or baked by another version.
    NotEyes,
    /// Ends before its eyes do.
    Short,
    /// An eye that isn't inside the picture.
    Outside,
}

impl std::fmt::Display for EyeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            EyeError::NotEyes => "not a character's baked eyes",
            EyeError::Short => "the baked eyes end early",
            EyeError::Outside => "an eye lies outside the picture",
        })
    }
}

impl std::error::Error for EyeError {}

/// Bytes a pixel of an eye: iris (3), how much iris (1), the white (3), how much eyeball (1), how
/// much eye at all (1), inside the ball (1), the shut picture (3).
const BYTES: usize = 13;

pub(crate) struct Eye {
    pub x0: usize,
    pub y0: usize,
    pub w: usize,
    pub h: usize,
    /// The ball's middle and radius, from the eye's own corner.
    pub c: (f32, f32),
    pub r: f32,
    iris: (f32, f32),
    /// How far the iris can go before the rim: left, right, up, down.
    room: [f32; 4],
    top: Vec<f32>,
    bottom: Vec<f32>,
    lash: Vec<f32>,
    px: Vec<[u8; BYTES]>,
    /// The columns and rows the ball is in: a look changes nothing outside them.
    pub ball: (Range<usize>, Range<usize>),
}

/// One character's eyes. None at all is a character that only moves.
#[derive(Default)]
pub struct Eyes {
    pub(crate) eyes: Vec<Eye>,
}

/// Where the eyes look and how far the lids are down.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Gaze {
    pub x: f32,
    pub y: f32,
    pub lid: f32,
    pub lower: f32,
    pub cheek: f32,
}

impl Gaze {
    /// How many steps each part has to its whole: finer than can be seen.
    const FINE: [f32; 5] = [64., 64., 128., 128., 32.];

    /// The gaze in those steps. Eyes that have all but stopped keep their steps, and cost nothing.
    pub(crate) fn steps(&self) -> [i32; 5] {
        let parts = [self.x, self.y, self.lid, self.lower, self.cheek];
        std::array::from_fn(|i| (parts[i] * Self::FINE[i]).round() as i32)
    }

    /// The gaze those steps are.
    pub(crate) fn of(steps: [i32; 5]) -> Self {
        let [x, y, lid, lower, cheek] = std::array::from_fn(|i| steps[i] as f32 / Self::FINE[i]);
        Gaze {
            x,
            y,
            lid,
            lower,
            cheek,
        }
    }
}

impl Eyes {
    pub fn none() -> Self {
        Self::default()
    }

    /// How many eyes there are to move.
    pub fn count(&self) -> usize {
        self.eyes.len()
    }

    /// From the bytes `script/bots/` bakes.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, EyeError> {
        let mut at = 0;
        let mut take = |n: usize| {
            let part = bytes.get(at..at + n).ok_or(EyeError::Short)?;
            at += n;
            Ok::<_, EyeError>(part)
        };
        if take(4)? != b"TPE1" {
            return Err(EyeError::NotEyes);
        }
        let word = |b: &[u8]| u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        let count = word(take(4)?) as usize;
        if count > 4 {
            return Err(EyeError::NotEyes);
        }
        let mut eyes = vec![];
        for _ in 0..count {
            let head = take(16)?;
            let n = |i: usize| word(&head[i * 4..]) as i32;
            let (x0, y0, w, h) = (n(0), n(1), n(2), n(3));
            // Each number alone before their sum: a damaged file's may be too large to add.
            let side = SIDE as i32;
            let inside = |from: i32, long: i32| {
                (0..side).contains(&from) && (2..=side).contains(&long) && from + long <= side
            };
            if !inside(x0, w) || !inside(y0, h) {
                return Err(EyeError::Outside);
            }
            let (x0, y0, w, h) = (x0 as usize, y0 as usize, w as usize, h as usize);
            let nums = take(40)?;
            let f = |i: usize| f32::from_bits(word(&nums[i * 4..]));
            let mut curve = || {
                Ok::<_, EyeError>(
                    take(w * 4)?
                        .chunks_exact(4)
                        .map(|b| f32::from_bits(word(b)))
                        .collect::<Vec<_>>(),
                )
            };
            let (top, bottom, lash) = (curve()?, curve()?, curve()?);
            let px: Vec<[u8; BYTES]> = take(w * h * BYTES)?
                .chunks_exact(BYTES)
                .map(|b| <[u8; BYTES]>::try_from(b).unwrap_or([0; BYTES]))
                .collect();
            let span = |of: &mut dyn Iterator<Item = bool>| {
                let has: Vec<bool> = of.collect();
                match has.iter().position(|h| *h) {
                    Some(first) => first..has.iter().rposition(|h| *h).unwrap_or(first) + 1,
                    None => 0..0,
                }
            };
            let ball = (
                span(&mut (0..w).map(|x| (0..h).any(|y| px[y * w + x][7] > 0))),
                span(&mut (0..h).map(|y| (0..w).any(|x| px[y * w + x][7] > 0))),
            );
            eyes.push(Eye {
                x0,
                y0,
                w,
                h,
                c: (f(0), f(1)),
                r: f(2),
                iris: (f(3), f(4)),
                room: [f(6), f(7), f(8), f(9)],
                top,
                bottom,
                lash,
                px,
                ball,
            });
        }
        Ok(Self { eyes })
    }

    /// Each eye's ball in a rig's units: middle and radius.
    pub(crate) fn balls(&self) -> Vec<(f32, f32, f32)> {
        // A pixel of the app's picture is two units wide, and its middle is one unit in.
        self.eyes
            .iter()
            .map(|e| {
                (
                    (e.x0 as f32 + e.c.0) * 2. + 1.,
                    (e.y0 as f32 + e.c.1) * 2. + 1.,
                    e.r * 2.,
                )
            })
            .collect()
    }
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

impl Eye {
    fn rgb(&self, x: usize, y: usize, from: usize) -> [f32; 3] {
        let p = &self.px[y * self.w + x];
        [p[from] as f32, p[from + 1] as f32, p[from + 2] as f32]
    }

    /// The iris picture at a place between pixels; past its edge, its edge.
    fn iris_at(&self, x: f32, y: f32) -> ([f32; 3], f32) {
        let inside = x > -1. && y > -1. && x < self.w as f32 && y < self.h as f32;
        let (cx, cy) = (
            x.clamp(0., self.w as f32 - 1.),
            y.clamp(0., self.h as f32 - 1.),
        );
        let (x0, y0) = ((cx as usize).min(self.w - 2), (cy as usize).min(self.h - 2));
        let (tx, ty) = (cx - x0 as f32, cy - y0 as f32);
        let rgb = mix(
            mix(self.rgb(x0, y0, 0), self.rgb(x0 + 1, y0, 0), tx),
            mix(self.rgb(x0, y0 + 1, 0), self.rgb(x0 + 1, y0 + 1, 0), tx),
            ty,
        );
        let a = |x: usize, y: usize| self.px[y * self.w + x][3] as f32 / 255.;
        let much = if inside {
            let top = a(x0, y0) + (a(x0 + 1, y0) - a(x0, y0)) * tx;
            let low = a(x0, y0 + 1) + (a(x0 + 1, y0 + 1) - a(x0, y0 + 1)) * tx;
            top + (low - top) * ty
        } else {
            0.
        };
        (rgb, much)
    }

    /// The shut picture at column `x`, between two rows.
    fn shut_at(&self, x: usize, y: f32) -> [f32; 3] {
        let y = y.clamp(0., self.h as f32 - 1.);
        let y0 = (y as usize).min(self.h - 2);
        mix(self.rgb(x, y0, 10), self.rgb(x, y0 + 1, 10), y - y0 as f32)
    }

    /// The eye as `gaze` has it, over `open`: the picture's own pixels there, row by row, each
    /// red, green and blue from 0 to 255. With the gaze at rest this is `open`. Only the columns
    /// and rows of `part` are written.
    pub(crate) fn draw(
        &self,
        gaze: Gaze,
        open: &[[f32; 3]],
        out: &mut [[f32; 3]],
        part: (Range<usize>, Range<usize>),
    ) {
        debug_assert!(open.len() == self.w * self.h && out.len() == open.len());
        let [left, right, up, down] = self.room;
        // It may slip a little under the rim, as in the pictures that look aside.
        let ox = gaze.x * (if gaze.x > 0. { right } else { left } + 2.5);
        let oy = gaze.y * (if gaze.y > 0. { down } else { up } + 1.5);
        let moved = ox.abs() + oy.abs() > 1e-6;
        // An iris on a ball: it narrows as it goes round.
        let round = ox.hypot(oy) / self.r.max(0.5);
        let narrow = 1. - 0.25 * round.min(1.).powi(2);
        let (sin, cos) = oy.atan2(ox).sin_cos();
        let away = ((ox.abs() + oy.abs()) * 4.).min(1.);
        let lid = gaze.lid.clamp(0., 1.);
        let lower = gaze
            .lower
            .max(lid * lid * (3. - 2. * lid) * lid)
            .clamp(0., 1.);
        let lids = lid > 0. || lower > 0.;
        let fade = (lid.max(lower) * 5.).min(1.);
        for y in part.1 {
            for x in part.0.clone() {
                let i = y * self.w + x;
                let p = &self.px[i];
                let mut rgb = open[i];
                let ball = p[7] as f32 / 255. * away;
                if moved && ball > 0. {
                    let (dx, dy) = (x as f32 - (self.iris.0 + ox), y as f32 - (self.iris.1 + oy));
                    let (u, v) = ((dx * cos + dy * sin) / narrow, -dx * sin + dy * cos);
                    let (iris, much) = self.iris_at(
                        self.iris.0 + u * cos - v * sin,
                        self.iris.1 + u * sin + v * cos,
                    );
                    let white = [p[4] as f32, p[5] as f32, p[6] as f32];
                    rgb = mix(rgb, mix(white, iris, much), ball);
                }
                if lids {
                    // A lid is skin over a ball: half way down its edge still arches, and a glad
                    // cheek pushes the lower one up in the middle.
                    let across = (x as f32 - self.c.0) / self.r.max(0.5);
                    let dome = (1. - across * across).clamp(0., 1.);
                    let (top, bottom, lash) = (self.top[x], self.bottom[x], self.lash[x]);
                    let edge =
                        top + (lash - top) * lid - 0.34 * self.r * 4. * lid * (1. - lid) * dome;
                    let under = (bottom
                        - (bottom - lash) * lower
                        - 0.30 * self.r * gaze.cheek.clamp(0., 1.) * (1. - lower) * dome)
                        .max(edge);
                    let eye = p[8] as f32 / 255.;
                    let inside = p[9] as f32 / 255.;
                    let much = eye * (inside + (1. - inside) * fade);
                    let yf = y as f32;
                    if lower > 0. {
                        let a = ((yf - (under - 0.25)) * 2.).clamp(0., 1.)
                            * much
                            * (lower / 0.3).min(1.);
                        if a > 0. {
                            rgb = mix(
                                rgb,
                                self.shut_at(x, yf - (under - lash) + 1.25 * (1. - lower)),
                                a,
                            );
                        }
                    }
                    // It slides out from under the brow; its edge is the lash.
                    let a = ((edge + 0.8 - yf) * 2.).clamp(0., 1.) * (lid / 0.12).min(1.) * much;
                    if a > 0. {
                        rgb = mix(rgb, self.shut_at(x, yf + (lash - edge)), a);
                    }
                }
                out[i] = rgb;
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Two round eyes, baked by hand: 40 pixels a side at (70, 86) and (140, 86).
    pub(crate) fn baked() -> Vec<u8> {
        let mut out = b"TPE1".to_vec();
        out.extend(2u32.to_le_bytes());
        for x0 in [70i32, 140] {
            for n in [x0, 86, 40, 40] {
                out.extend(n.to_le_bytes());
            }
            for f in [20f32, 20., 15., 20., 20., 7., 6., 6., 4., 4.] {
                out.extend(f.to_le_bytes());
            }
            for curve in [6f32, 34., 28.] {
                for _ in 0..40 {
                    out.extend(curve.to_le_bytes());
                }
            }
            for y in 0..40 {
                for x in 0..40 {
                    let d = (x as f32 - 20.).hypot(y as f32 - 20.);
                    let part = |r: f32| ((r - d).clamp(0., 1.) * 255.) as u8;
                    let lash = if (27..30).contains(&y) {
                        [60, 40, 30]
                    } else {
                        [200, 150, 100]
                    };
                    out.extend([
                        20,
                        20,
                        30,
                        part(7.),
                        240,
                        240,
                        240,
                        part(15.),
                        part(17.),
                        part(16.),
                    ]);
                    out.extend(lash);
                }
            }
        }
        out
    }

    #[test]
    fn what_is_not_baked_eyes_is_refused() {
        assert_eq!(
            Eyes::from_bytes(b"nope, not eyes").err(),
            Some(EyeError::NotEyes)
        );
        let whole = baked();
        assert_eq!(
            Eyes::from_bytes(&whole[..whole.len() - 9]).err(),
            Some(EyeError::Short)
        );
        let mut outside = whole.clone();
        outside[8..12].copy_from_slice(&250i32.to_le_bytes());
        assert_eq!(Eyes::from_bytes(&outside).err(), Some(EyeError::Outside));
        // Numbers too large to add are outside too, in any of the four places.
        for at in [8, 12, 16, 20] {
            for huge in [i32::MAX, i32::MAX - 1, 257, -1, i32::MIN] {
                let mut outside = whole.clone();
                outside[at..at + 4].copy_from_slice(&huge.to_le_bytes());
                assert_eq!(Eyes::from_bytes(&outside).err(), Some(EyeError::Outside));
            }
        }
        let eyes = Eyes::from_bytes(&whole).unwrap();
        assert_eq!(eyes.eyes.len(), 2);
        assert_eq!(eyes.balls()[1], (321., 213., 30.));
        assert_eq!(eyes.eyes[0].ball, (6..35, 6..35));
    }

    #[test]
    fn eyes_at_rest_are_the_picture_and_shut_eyes_are_the_shut_picture() {
        let eyes = Eyes::from_bytes(&baked()).unwrap();
        let eye = &eyes.eyes[0];
        let open: Vec<[f32; 3]> = (0..1600).map(|i| [i as f32 % 255., 100., 50.]).collect();
        let mut out = vec![[0.; 3]; 1600];
        eye.draw(Gaze::default(), &open, &mut out, (0..40, 0..40));
        assert_eq!(out, open);
        // Looking aside moves pixels in the ball and none outside it.
        eye.draw(
            Gaze {
                x: 0.8,
                ..Gaze::default()
            },
            &open,
            &mut out,
            eye.ball.clone(),
        );
        let changed = |x: usize, y: usize| out[y * 40 + x] != open[y * 40 + x];
        assert!(changed(28, 20), "the iris has gone right");
        assert!(!changed(2, 2) && !changed(37, 37), "the corners are skin");
        // Shut: the middle of the eye is lid, and the lash is on its line.
        eye.draw(
            Gaze {
                lid: 1.,
                ..Gaze::default()
            },
            &open,
            &mut out,
            (0..40, 0..40),
        );
        assert_eq!(out[20 * 40 + 20], [200., 150., 100.]);
        assert_eq!(out[28 * 40 + 20], [60., 40., 30.]);
    }
}
