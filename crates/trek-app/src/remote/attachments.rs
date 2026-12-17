//! The images attached to a message, for the phone's bubbles and its full-screen view: read
//! from where the Mac keeps them, scaled down and sent as JPEG, a few megabytes at most.

use crate::workspace::Workspace;
use gpui_kit::Context;
use std::path::{Path, PathBuf};
use trek_core::store::Item;
use trek_remote as tr;

/// The most bytes one image takes on the wire (before base64); a larger one is sent smaller.
const MAX_BYTES: usize = 3 << 20;
/// The most of a long picture sent whole: as tall as a phone can draw (its textures stop at
/// 16,384 pixels), and as many pixels as it can hold decoded (48 MB) while it's shown.
const LONG_TALLEST: f64 = 16_000.;
const LONG_PIXELS: f64 = 12_000_000.;

impl Workspace {
    pub(super) fn remote_attachment(
        &mut self,
        req: tr::AttachmentRequest,
        reply: tr::Reply<tr::Attachment>,
        cx: &mut Context<Self>,
    ) {
        // The path once the thread is read in; the image is made off the main thread.
        let (found, path) = tokio::sync::oneshot::channel();
        let (id, item_id, index) = (
            req.thread_id.clone(),
            req.item_id.clone(),
            req.index as usize,
        );
        self.when_loaded(req.thread_id.clone(), found, cx, move |ws, _| {
            let live = ws
                .live
                .get(&id)
                .ok_or_else(|| tr::HostError::not_found("No such thread"))?;
            let ix = item_id
                .strip_prefix('i')
                .and_then(|n| n.parse::<usize>().ok())
                .filter(|ix| *ix < live.items.len());
            match ix.map(|ix| &live.items[ix]) {
                Some(Item::User { images, .. }) => images
                    .get(index)
                    .map(PathBuf::from)
                    .ok_or_else(|| tr::HostError::not_found("That message has no such image")),
                _ => Err(tr::HostError::not_found("No such message")),
            }
        });
        let max = req
            .max_px
            .unwrap_or(tr::MAX_ATTACHMENT_PX)
            .clamp(64, tr::MAX_ATTACHMENT_PX);
        let (thread_id, item_id, long) = (req.thread_id, req.item_id, req.long);
        cx.spawn(async move |_, cx| {
            let made = match path.await {
                Ok(Ok(path)) => {
                    cx.background_executor()
                        .spawn(async move { jpeg(&path, max, long) })
                        .await
                }
                Ok(Err(e)) => Err(e),
                Err(_) => Err(tr::HostError::other("Trek is closing")),
            };
            let _ = reply.send(made.map(|made| tr::Attachment {
                thread_id,
                item_id,
                index: index as u32,
                mime: "image/jpeg".into(),
                data: tr::base64(&made.bytes),
                width: made.width,
                height: made.height,
                cut: made.cut,
            }));
        })
        .detach();
    }
}

/// An image as it's sent.
pub struct Jpeg {
    pub bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
    /// Only the top of a long one.
    pub cut: bool,
}

/// The image at `path` as a JPEG that fits in `max` pixels a side and `MAX_BYTES`; of a long
/// picture, the part `long` asks for, `max` pixels wide at most.
pub fn jpeg(path: &Path, max: u32, long: Option<tr::LongPicture>) -> tr::HostResult<Jpeg> {
    let mut image = image::ImageReader::open(path)
        .and_then(|r| r.with_guessed_format())
        .map_err(|_| {
            tr::HostError::not_found(format!(
                "That image isn't on {} any more",
                crate::words::words().this_computer
            ))
        })?
        .decode()
        .map_err(|e| tr::HostError::other(format!("That image couldn't be read: {e}")))?;
    let long = long.filter(|_| crate::long_picture::is_long((image.width(), image.height())));
    if long == Some(tr::LongPicture::Top) {
        image = image.crop_imm(0, 0, image.width(), image.width());
    }
    // A long one is for reading: coarser before it's narrower.
    let qualities: &[u8] = if long.is_some() { &[82, 68] } else { &[82] };
    let mut side = if long == Some(tr::LongPicture::Whole) {
        long_side((image.width(), image.height()), max)
    } else {
        max
    };
    loop {
        let scaled = if image.width().max(image.height()) > side {
            image.resize(side, side, image::imageops::FilterType::Triangle)
        } else {
            image.clone()
        };
        // Transparent parts on white, as a JPEG has none.
        let rgba = scaled.to_rgba8();
        let mut rgb = image::RgbImage::new(rgba.width(), rgba.height());
        for (out, px) in rgb.pixels_mut().zip(rgba.pixels()) {
            let [r, g, b, a] = px.0;
            let over = |c: u8| ((c as u32 * a as u32 + 255 * (255 - a as u32)) / 255) as u8;
            *out = image::Rgb([over(r), over(g), over(b)]);
        }
        for quality in qualities {
            let mut bytes = vec![];
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, *quality)
                .encode_image(&rgb)
                .map_err(|e| tr::HostError::other(format!("Couldn't make the image: {e}")))?;
            if bytes.len() <= MAX_BYTES || side <= 256 {
                return Ok(Jpeg {
                    bytes,
                    width: rgb.width(),
                    height: rgb.height(),
                    cut: long == Some(tr::LongPicture::Top),
                });
            }
        }
        side = side * 3 / 4;
    }
}

/// How tall a long picture `w`×`h` is sent whole: `max` wide at most, within `LONG_TALLEST` and
/// `LONG_PIXELS`.
fn long_side((w, h): (u32, u32), max: u32) -> u32 {
    let (w, h) = (w as f64, h as f64);
    let k = (max as f64 / w)
        .min(LONG_TALLEST / h)
        .min((LONG_PIXELS / (w * h)).sqrt())
        .min(1.);
    (h * k).floor() as u32
}

#[cfg(test)]
mod tests {
    use super::{LONG_PIXELS, MAX_BYTES, jpeg, long_side};
    use trek_remote::LongPicture::{Top, Whole};

    #[test]
    fn a_long_picture_is_sent_readable_and_any_other_as_before() {
        let dir = std::env::temp_dir().join(format!("trek-sent-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = |name: &str, w, h| {
            let path = dir.join(name);
            // Red down to its width, blue from there on.
            image::RgbImage::from_fn(w, h, |_, y| {
                image::Rgb(if y < w { [255, 0, 0] } else { [0, 0, 255] })
            })
            .save(&path)
            .unwrap();
            path
        };
        let sent = |path: &std::path::Path, max, long| {
            let made = jpeg(path, max, long).unwrap();
            assert!(made.bytes.len() <= MAX_BYTES);
            (made.width, made.height, made.cut)
        };
        let page = file("page.png", 390, 3900);
        // An older Trek on the phone doesn't ask: the strip it always had.
        assert_eq!(sent(&page, 1200, None), (120, 1200, false));
        assert_eq!(sent(&page, 1200, Some(Top)), (390, 390, true));
        assert_eq!(sent(&page, 200, Some(Top)), (200, 200, true));
        assert_eq!(sent(&page, 2048, Some(Whole)), (390, 3900, false));
        assert_eq!(sent(&page, 195, Some(Whole)), (195, 1950, false));
        // The top is the top.
        let top = jpeg(&page, 390, Some(Top)).unwrap();
        let top = image::load_from_memory(&top.bytes).unwrap().into_rgb8();
        assert!(top.pixels().all(|px| px.0[0] > 200 && px.0[2] < 60));
        // A phone's screen is whole, whatever is asked.
        let screen = file("screen.png", 1179, 2556);
        for long in [None, Some(Top), Some(Whole)] {
            assert_eq!(sent(&screen, 1278, long), (590, 1278, false), "{long:?}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_whole_one_keeps_its_width_until_its_too_much() {
        assert_eq!(long_side((390, 11716), 2048), 11716);
        // 12.5 million pixels: a little narrower, 1411 across.
        let side = long_side((1440, 8686), 2048);
        let wide = 1440. * side as f64 / 8686.;
        assert!(
            wide > 1400. && wide * side as f64 <= LONG_PIXELS,
            "{wide}×{side}"
        );
        // As tall as a phone can draw.
        assert_eq!(long_side((390, 40000), 2048), 16_000);
        assert_eq!(long_side((2880, 9000), 1440), 4500);
    }
}
