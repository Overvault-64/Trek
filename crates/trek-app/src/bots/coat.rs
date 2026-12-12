//! Procedural pile for the moving parts of a portrait. Only the material is
//! cached. The face, ears, feet and body keep their own poses.
use super::plush::COLORS;
use gpui_kit::RenderImage;
use image::{Frame, Rgba, RgbaImage};
use std::sync::{Arc, OnceLock};

pub(super) fn coat(palette: u8, body: bool) -> Arc<RenderImage> {
    // Two patches per color, about 1.4 MiB total in BGRA.
    static PATCHES: [OnceLock<Arc<RenderImage>>; 16] = [const { OnceLock::new() }; 16];
    PATCHES[palette as usize * 2 + usize::from(body)]
        .get_or_init(|| {
            let (_, light, dark) = COLORS[palette as usize];
            Arc::new(RenderImage::new(vec![Frame::new(pile(light, dark, body))]))
        })
        .clone()
}

fn pile(light: u32, dark: u32, body: bool) -> RgbaImage {
    let size = if body { 192 } else { 80 };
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
            let u = if body { x * (1. - y * 0.09) } else { x };
            let r2 = if body {
                u.abs().powf(2.45) + y.abs().powf(2.45)
            } else {
                x * x + y * y
            };
            if r2 > 1. {
                continue;
            }
            let z = (1. - r2).sqrt();
            let sun = (0.54 * z - 0.24 * x - 0.43 * y).clamp(0., 1.);
            let shade = 0.83 + 0.17 * z + 0.07 * (1. - z) - 0.09 * y;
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
            let length = if body {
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
    fn material_is_shared_and_has_a_soft_boundary() {
        let patch = coat(0, true);
        assert!(Arc::ptr_eq(&patch, &coat(0, true)));
        let pixels = patch.as_bytes(0).unwrap();
        assert_eq!(pixels[3], 0);
        assert_eq!(pixels[(96 * 192 + 96) * 4 + 3], 255);
        assert!(pixels.chunks_exact(4).any(|p| (1..255).contains(&p[3])));
    }
}
