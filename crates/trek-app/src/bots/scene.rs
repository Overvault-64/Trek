//! Shared geometry for desktop animation and the companion's still PNG.
//! All measurements are fractions of the portrait square.
use super::{Avatar, Features, coat, plush::Mood};
use gpui_kit::*;
use image::{Rgba, RgbaImage, imageops};
use std::sync::Arc;

const INK: u32 = 0x242039;
const MILK: u32 = 0xfff9f4;
const PINK: u32 = 0xff88ae;
const MINT: u32 = 0x70e0cf;
const BERRY: u32 = 0xba356d;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Character {
    pub n: u8,
    pub features: Features,
}

impl Character {
    pub(crate) fn key(self) -> String {
        let Features {
            eyes,
            mouth,
            accessory,
        } = self.features;
        format!("fluff-v1-{}-{eyes}-{mouth}-{accessory}", self.n)
    }

    pub(crate) fn png(self) -> image::ImageResult<Vec<u8>> {
        const SIDE: u32 = 192;
        let mut out = RgbaImage::new(SIDE, SIDE);
        for part in pose(self, Frame::default()).0 {
            let [x, y, w, h] = part.rect.map(|v| (v * SIDE as f32).round() as i32);
            let (w, h) = (w.max(1) as u32, h.max(1) as u32);
            let layer = match part.paint {
                Paint::Pile(texture) => {
                    let mut bytes = texture.as_bytes(0).expect("single frame").to_vec();
                    for pixel in bytes.chunks_exact_mut(4) {
                        pixel.swap(0, 2);
                    }
                    let side = texture.size(0).width.0 as u32;
                    let src = RgbaImage::from_raw(side, side, bytes).expect("square patch");
                    imageops::resize(&src, w, h, imageops::FilterType::Triangle)
                }
                Paint::Solid(rgb, a) => {
                    let r = w.min(h) as f32 / 2.;
                    RgbaImage::from_fn(w, h, |i, j| {
                        let edge = |i: u32, len: u32| (r - 0.5 - i.min(len - 1 - i) as f32).max(0.);
                        let coverage = (r + 0.5 - edge(i, w).hypot(edge(j, h))).clamp(0., 1.);
                        Rgba([
                            (rgb >> 16) as u8,
                            (rgb >> 8) as u8,
                            rgb as u8,
                            (255. * a * coverage) as u8,
                        ])
                    })
                }
            };
            imageops::overlay(&mut out, &layer, x.into(), y.into());
        }
        let mut bytes = std::io::Cursor::new(Vec::new());
        out.write_to(&mut bytes, image::ImageFormat::Png)?;
        Ok(bytes.into_inner())
    }
}

enum Paint {
    Pile(Arc<RenderImage>),
    Solid(u32, f32),
}
struct Part {
    rect: [f32; 4],
    paint: Paint,
}
pub(super) struct Scene(Vec<Part>);
impl Scene {
    fn add(&mut self, x: f32, y: f32, w: f32, h: f32, paint: Paint) {
        self.0.push(Part {
            rect: [x - w / 2., y - h / 2., w, h],
            paint,
        });
    }
    fn dot(&mut self, x: f32, y: f32, w: f32, h: f32, color: u32) {
        self.add(x, y, w, h, Paint::Solid(color, 1.));
    }
    fn arc(&mut self, x: f32, y: f32, width: f32, rise: f32, stroke: f32, color: u32) {
        for i in -4..=4 {
            let d = i as f32 / 4.;
            self.dot(x + width * d / 2., y + rise * d * d, stroke, stroke, color);
        }
    }
    pub(super) fn paint(self, b: Bounds<Pixels>, window: &mut Window) {
        let s = b.size.width;
        for part in self.0 {
            let [x, y, w, h] = part.rect;
            let rect = Bounds::new(b.origin + point(s * x, s * y), size(s * w, s * h));
            match part.paint {
                Paint::Pile(data) => {
                    let _ = window.paint_image(rect, rect, Default::default(), data, 0, false);
                }
                Paint::Solid(color, a) => window.paint_quad(
                    // scale: ok — portrait ellipses use half their short side at every size.
                    fill(rect, Hsla::from(rgb(color)).opacity(a)).corner_radii(s * (w.min(h) / 2.)),
                ),
            }
        }
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct Frame {
    pub mood: Mood,
    pub time: f32,
    pub hover: bool,
    pub pat: f32,
    pub arrive: f32,
    pub look: (f32, f32),
    pub asleep: bool,
}

pub(super) fn pose(c: Character, f: Frame) -> Scene {
    let mut p = Scene(Vec::with_capacity(40));
    let n = Avatar::shape(c.n);
    let palette = Avatar::palette(c.n);
    let mood = f.mood;
    let t = f.time;
    let wobble = (t * [2.3, 3.2, 1.8, 2.1, 3.7, 2.7, 3.1, 2.5][n as usize - 1]).sin();
    let lively = if f.asleep { 0.25 } else { 1. };
    let beat = wobble * lively;
    let pop = f.pat.max(f.arrive);
    let lift = pop * 0.105
        + if mood == Mood::Working {
            (t * 6.).sin() * 0.027
        } else {
            0.
        };
    let bob = if f.asleep { -0.046 } else { beat * 0.019 } + lift;
    let gaze = f.look.0;
    let x = 0.5
        + gaze * 0.027
        + match n {
            3 | 4 => beat * 0.035,
            7 => beat * 0.022,
            _ => 0.,
        };
    let (w, h, spacing, eye, mouth) = match n {
        1 => (0.76, 0.65, 0.138, 1, 1), // bear
        2 => (0.67, 0.55, 0.113, 2, 2), // hare
        3 => (0.61, 0.62, 0.109, 3, 1), // long, swinging ears
        4 => (0.62, 0.69, 0.127, 1, 3), // sprout
        5 => (0.80, 0.58, 0.159, 4, 2), // pointed ears, broad cheeks
        6 => (0.87, 0.44, 0.19, 2, 3),  // low, rippling feet
        7 => (0.46, 0.69, 0.092, 3, 4), // fluttering wings
        _ => (0.68, 0.58, 0.142, 4, 1), // spiny crown
    };
    let y = 0.87 - h / 2. - bob;
    let face = y
        + 0.012
        + f.look.1 * 0.04
        + match mood {
            Mood::Thinking => -0.068,
            Mood::Sad => 0.046,
            Mood::Working => 0.026,
            _ => 0.,
        };
    p.add(0.5, 0.909, 0.62 - lift, 0.067, Paint::Solid(0, 0.13));
    let fur = |p: &mut Scene, x, y, w: f32, h: f32| {
        p.add(
            x,
            y,
            w * 1.12,
            h * 1.12,
            Paint::Pile(coat::coat(palette, false)),
        )
    };
    for side in [-1., 1.] {
        let foot = if n == 6 { 0.30 } else { w * 0.265 };
        fur(
            &mut p,
            x + side * foot,
            0.844 - lift + if n == 6 { side * beat * 0.046 } else { 0. },
            0.20,
            0.14,
        );
        match n {
            1 => fur(
                &mut p,
                x + side * 0.221,
                0.23 - bob * 0.7 + beat * side * 0.02,
                0.268,
                0.268,
            ),
            2 => fur(
                &mut p,
                x + side * (0.145 + beat * 0.032),
                0.24 - bob * 0.42 + side * beat * 0.036,
                0.157,
                0.41,
            ),
            3 => fur(
                &mut p,
                x + side * (0.323 + beat * 0.024),
                y + 0.038 + beat * side * 0.044,
                0.225,
                0.505,
            ),
            4 => fur(
                &mut p,
                x + side * 0.091 + 0.034 * beat,
                0.141 + side * 0.035 - lift * 0.52,
                0.222,
                0.139,
            ),
            5 => {
                for j in 0..5 {
                    let d = j as f32 / 4.;
                    fur(
                        &mut p,
                        x + side * (0.32 - 0.08 * d),
                        0.155 + 0.229 * d - lift * 0.6 + side * beat * 0.019,
                        0.088 + 0.223 * d,
                        0.134,
                    );
                }
            }
            6 => fur(
                &mut p,
                x + side * 0.102,
                0.86 - lift - side * beat * 0.042,
                0.182,
                0.163,
            ),
            7 => {
                let spread = 0.274 + 0.052 * beat;
                fur(
                    &mut p,
                    x + side * spread,
                    y - 0.111,
                    0.317 + beat * 0.053,
                    0.404,
                );
                fur(&mut p, x + side * spread, y + 0.153, 0.25, 0.225);
            }
            _ => {
                for j in 0..3 {
                    let angle = (j as f32 + 0.5) * 0.515;
                    fur(
                        &mut p,
                        x + side * angle.sin() * 0.34,
                        y - angle.cos() * (0.339 + beat * 0.031),
                        0.191,
                        0.232,
                    );
                }
            }
        }
    }
    let stretch = beat * 0.018 + pop * 0.034 + if f.asleep { -0.066 } else { 0. };
    p.add(
        x,
        y + stretch * 0.28,
        (w - stretch) * 1.12,
        (h + stretch) * 1.12,
        Paint::Pile(coat::coat(palette, true)),
    );
    let cx = x + gaze * 0.057;
    let eyes = match c.features.eyes {
        v @ 1..=4 => v,
        _ => eye,
    };
    let mouth = match c.features.mouth {
        v @ 1..=4 => v,
        _ => mouth,
    };
    let happy = f.pat > 0. || f.hover || mood == Mood::Happy;
    let blink = t > 0. && t % 4.3 < 0.25;
    for side in [-1., 1.] {
        let ex = cx + side * spacing;
        let ey = face
            + side
                * match n {
                    3 => beat * 0.027,
                    4 => gaze * 0.037,
                    8 => 0.014 * beat,
                    _ => 0.,
                };
        if f.asleep || blink {
            p.dot(ex, ey, 0.092, 0.029, INK);
        } else if happy {
            p.arc(ex, ey - 0.022, 0.097, 0.048, 0.036, INK);
        } else {
            let (ew, eh) = match eyes {
                2 => (0.07, 0.151),
                3 => (0.109, 0.122),
                4 => (0.093, 0.070),
                _ => (0.083, 0.097),
            };
            p.dot(
                ex,
                ey,
                ew,
                if mood == Mood::Alert { 0.168 } else { eh },
                INK,
            );
            if eyes != 4 {
                p.dot(ex - 0.012, ey - 0.022, 0.028, 0.028, MILK);
            }
            if eyes == 3 {
                p.dot(ex + 0.024, ey + 0.018, 0.019, 0.019, MILK);
            }
            if mood == Mood::Sad {
                p.dot(ex - side * 0.026, ey - 0.097, 0.085, 0.026, INK);
            }
        }
        p.add(
            ex + side * 0.065,
            ey + 0.072,
            0.084,
            0.042,
            Paint::Solid(PINK, 0.65),
        );
    }
    let lip = face + 0.096;
    if mood == Mood::Sad && !happy {
        p.arc(cx, lip, 0.092, 0.031, 0.026, INK);
    } else if mood == Mood::Alert || f.asleep {
        p.dot(cx, lip, 0.045, 0.057, INK);
    } else {
        match mouth {
            1 => p.arc(cx, lip + 0.015, 0.105, -0.029, 0.026, INK),
            2 => {
                for d in [-1., 1.] {
                    p.arc(cx + d * 0.031, lip + 0.008, 0.065, -0.022, 0.023, INK);
                }
            }
            3 => p.dot(cx, lip, 0.061, 0.046, INK),
            _ => {}
        }
    }
    match c.features.accessory {
        1 => {
            // round glasses
            for side in [-1., 1.] {
                for i in 0..24 {
                    let a = i as f32 * std::f32::consts::TAU / 24.;
                    p.dot(
                        cx + side * spacing + 0.102 * a.cos(),
                        face + 0.102 * a.sin(),
                        0.033,
                        0.033,
                        INK,
                    );
                }
            }
            p.dot(cx, face, 2. * (spacing - 0.084).max(0.03), 0.031, INK);
        }
        2 => {
            // bow
            let (bx, by) = (x + w * 0.28, y - h * 0.41);
            for side in [-1., 1.] {
                p.dot(bx + side * 0.077, by, 0.142, 0.154, BERRY);
                p.dot(bx + side * 0.084, by - 0.019, 0.113, 0.10, PINK);
            }
            p.dot(bx, by, 0.081, 0.085, MILK);
        }
        3 => {
            let sy = 0.813 - lift;
            p.dot(x + w * 0.24, sy + 0.035, 0.093, 0.197, 0x176960);
            p.dot(x, sy, w * 0.82, 0.094, 0x24847d);
            p.dot(x, sy - 0.021, w * 0.78, 0.048, MINT);
        }
        _ => {}
    }
    // A travelling thought, a tap of the paws at work, and a shower of
    // sparkles at completion. Their resting frames remain legible when still.
    if mood == Mood::Thinking {
        for i in 0..3 {
            let wave = (t * 5. - i as f32).sin();
            p.dot(
                0.71 + i as f32 * 0.083,
                0.15 - 0.027 * wave,
                0.062,
                0.062,
                MINT,
            );
        }
    }
    if mood == Mood::Working {
        for side in [-1., 1.] {
            fur(
                &mut p,
                x + side * w * 0.27,
                face + 0.14 + side * (t * 7.).sin() * 0.039,
                0.16,
                0.15,
            );
        }
    }
    if mood == Mood::Happy && f.arrive > 0. {
        for (x, y) in [(0.12, 0.30), (0.32, 0.14), (0.92, 0.45)] {
            p.dot(x, y - lift, 0.12 * pop, 0.036, MINT);
            p.dot(x, y - lift, 0.036, 0.12 * pop, MINT);
        }
    }
    if pop > 0.03 || mood == Mood::Alert {
        let (x, y) = (0.865, 0.162 - lift * 0.5 + 0.03 * (t * 4.).sin());
        if mood == Mood::Alert && f.pat <= 0. {
            p.dot(x, y, 0.111, 0.201, INK);
            p.dot(x, y - 0.029, 0.032, 0.076, MILK);
            p.dot(x, y + 0.039, 0.033, 0.034, MILK);
        } else {
            p.dot(x, y, 0.16 * pop, 0.049, MINT);
            p.dot(x, y, 0.049, 0.16 * pop, MINT);
        }
    }
    p
}

#[cfg(test)]
mod tests {
    use super::{Character, Features};

    #[test]
    fn phone_uses_the_exact_look_and_transparent_background() {
        let base = Character {
            n: 2,
            features: Features::default(),
        };
        let bytes = base.png().unwrap();
        let image = image::load_from_memory(&bytes).unwrap().to_rgba8();
        assert_eq!(image.get_pixel(0, 0)[3], 0);
        assert_eq!(image.get_pixel(96, 96)[3], 255);
        for (n, eyes, mouth, accessory) in [
            (1, 0, 0, 0),
            (129, 0, 0, 0),
            (2, 3, 0, 0),
            (2, 0, 1, 0),
            (2, 0, 0, 1),
            (2, 0, 0, 2),
            (2, 0, 0, 3),
        ] {
            let other = Character {
                n,
                features: Features {
                    eyes,
                    mouth,
                    accessory,
                },
            };
            assert_ne!(base.key(), other.key());
            assert!(bytes != other.png().unwrap());
        }
    }
}
