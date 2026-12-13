//! Procedural pile for the moving parts of a portrait. Only the material is
//! cached. The face, ears, feet and body keep their own poses.
use super::plush::COLORS;
use gpui_kit::RenderImage;
use image::{Frame, Rgba, RgbaImage};
use std::sync::{Arc, OnceLock};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Cut {
    Body,
    Round,
    Ear,
    Dome,
    Band,
    Tail,
    Bow,
    Knot,
    Shadow,
    Rim,
}

// Only the first four cuts vary by coat color. The rest share one material
// across the whole picker and every animated portrait.
pub(super) fn patch(palette: u8, cut: Cut) -> Arc<RenderImage> {
    use Cut::*;
    static PATCHES: [OnceLock<Arc<RenderImage>>; 38] = [const { OnceLock::new() }; 38];
    let (index, light, dark) = match cut {
        Body | Round | Ear | Dome => {
            let (_, light, dark) = COLORS[palette as usize];
            (palette as usize * 4 + cut as usize, light, dark)
        }
        Band => (32, 0x8eeddc, 0x117771),
        Tail => (33, 0x63dacc, 0x125c65),
        Bow => (34, 0xffb1ca, 0xd42d68),
        Knot => (35, 0xfff0cf, 0xff9a9e),
        Shadow => (36, 0, 0),
        Rim => (37, 0, 0),
    };
    PATCHES[index]
        .get_or_init(|| Arc::new(RenderImage::new(vec![Frame::new(pile(light, dark, cut))])))
        .clone()
}

fn pile(light: u32, dark: u32, cut: Cut) -> RgbaImage {
    use Cut::*;
    let body = matches!(cut, Body | Dome);
    let size = if body || cut == Band { 192 } else { 80 };
    if matches!(cut, Shadow | Rim) {
        return RgbaImage::from_fn(size, size, |i, j| {
            let coord = |k: u32| (k as f32 + 0.5) * 2. / size as f32 - 1.;
            let r = coord(i).hypot(coord(j));
            if cut == Shadow {
                Rgba([0, 0, 0, (54. * (1. - r * r).max(0.).powi(3)) as u8])
            } else {
                Rgba([
                    76,
                    45,
                    49,
                    (255. * ((0.103 - (r - 0.84).abs()) * 40.).clamp(0., 1.)) as u8,
                ])
            }
        });
    }
    let mut pixels = RgbaImage::new(size, size);
    let radius = size as f32 * 0.435;
    let mid = size as f32 * 0.5;
    // Repeatable seed so recoloring keeps every strand in place.
    let mut seed = 314159_u32;
    let mut noise = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as f32 / u32::MAX as f32
    };
    let channel = |shift: u32| {
        let low = ((dark >> shift) & 255) as f32;
        (low, ((light >> shift) & 255) as f32 - low)
    };
    let bgra = [channel(0), channel(8), channel(16)];
    // Comb outward from the crown. A rounded, slightly wider base distinguishes
    // the torso from the oval ear and paw patches.
    for row in 0..size {
        for col in 0..size {
            let x = (col as f32 - mid) / radius;
            let y = (row as f32 - mid) / radius;
            // Map each outline into its own local coordinates so the light
            // and strands follow the curve all the way to the edge.
            let (x, y, power) = match cut {
                Body => (x * (1. - y * 0.09), y, 2.45),
                Ear => (x / (0.67 + 0.45 * y), y, 3.5),
                Dome => (x * (1. - y * 0.14), y, 2.0),
                Band => (x, (y - 0.35 + 0.85 * x * x) / 0.54, 5.),
                Tail => ((x - 0.21 * y) / 0.73, y, 3.),
                Bow => (x, y / (0.67 + 0.54 * x.abs()), 2.5),
                _ => (x, y, 2.),
            };
            let r2 = x.abs().powf(power) + y.abs().powf(power);
            if r2 > 1. {
                continue;
            }
            let z = (1. - r2).sqrt();
            let sun = (0.54 * z - 0.24 * x - 0.43 * y).clamp(0., 1.);
            let shade = if dark == super::plush::BUTTER {
                0.99 + 0.04 * z
            } else {
                0.83 + 0.17 * z + 0.07 * (1. - z) - 0.09 * y
            };
            // Raised rows of stitches follow the bend in the scarf.
            let shade = if matches!(cut, Band | Tail) {
                let (along, across) = if cut == Band {
                    (x * 78., y * 9.)
                } else {
                    (y * 22., x * 8.)
                };
                let stitch = (along + 1.6 * across.sin().abs()).cos();
                shade * (1. + 0.105 * stitch)
            } else {
                shade
            };
            let tone = bgra.map(|(base, span)| (base + span * sun) * shade);
            let mut root = [0; 4];
            for i in 0..3 {
                root[i] = tone[i] as u8;
            }
            root[3] = 255;
            if pixels.get_pixel(col, row)[3] == 0 {
                pixels.put_pixel(col, row, Rgba(root));
            } else {
                pixels.get_pixel_mut(col, row)[3] = 255;
            }
            let curl = (x * 13. + y * 5.).sin() * 0.18 + (noise() - 0.5) * 0.85;
            let dx = x + curl;
            let dy = y + 0.45 * z + (noise() - 0.5) * 0.50;
            let length = if cut == Band {
                2. + noise() * 4.
            } else if body {
                3. + noise() * 8.
            } else {
                1. + noise() * 3.5
            };
            let gain = (noise() - 0.5) * 0.34;
            let steps = length.ceil() as u32;
            for i in 0..=steps {
                let t = i as f32 / steps as f32;
                let fx = (col as f32 + dx * t * length + curl * t * t * 2.).round() as u32;
                let fy = (row as f32 + dy * t * length).round() as u32;
                let Some(p) = pixels.get_pixel_mut_checked(fx, fy) else {
                    continue;
                };
                let alpha = (1. - t * 0.84) * 0.83;
                let old = p[3] as f32 / 255. * (1. - alpha);
                for j in 0..3 {
                    let value = tone[j] * (1. + gain) + 18. * t;
                    p[j] = ((p[j] as f32 * old + value * alpha) / (alpha + old)) as u8;
                }
                p[3] = ((alpha + old) * 255.).round() as u8;
            }
        }
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shadow_fades_to_transparent_and_is_shared_across_palettes() {
        let shadow = patch(0, Cut::Shadow);
        assert!(Arc::ptr_eq(&shadow, &patch(7, Cut::Shadow)));
        let alpha = |x: usize| shadow.as_bytes(0).unwrap()[(40 * 80 + x) * 4 + 3];
        assert_eq!(alpha(0), 0);
        assert!(alpha(10) < alpha(20) && alpha(20) < alpha(40));
        assert_eq!(alpha(10), alpha(69));
    }

    #[test]
    fn material_is_shared_and_has_a_soft_boundary() {
        let body = patch(0, Cut::Body);
        assert!(Arc::ptr_eq(&body, &patch(0, Cut::Body)));
        let pixels = body.as_bytes(0).unwrap();
        assert_eq!(pixels[3], 0);
        assert_eq!(pixels[(96 * 192 + 96) * 4 + 3], 255);
        assert!(pixels.chunks_exact(4).any(|p| (1..255).contains(&p[3])));
    }
}
