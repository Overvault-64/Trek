//! Trek: one scale for every corner the app paints, so a theme can make the whole window squarer
//! or softer without each view knowing. Quads, their shadows and images go through
//! [`scaled_corners`] as they're painted. A corner that rounds off the shorter side (a pill, a
//! circle: a status dot, an avatar, a spinner) keeps its shape at any scale; only the corners of
//! cards, buttons, rows and the like change. The scale is the process's, 1 (as designed) until
//! [`set_corner_scale`] says otherwise.

use crate::{Bounds, Corners, Edges, Pixels, Size};
use std::sync::atomic::{AtomicU32, Ordering};

static SCALE: AtomicU32 = AtomicU32::new(0x3F80_0000); // 1.0

/// The largest scale taken.
pub const MAX_CORNER_SCALE: f32 = 2.0;

/// Scale every corner the app paints from the next frame on: 0 squares them, 1 is as each element
/// asks, up to [`MAX_CORNER_SCALE`]. Pills and circles stay round. A value that isn't a number
/// is taken as 1.
pub fn set_corner_scale(scale: f32) {
    let scale = if scale.is_finite() {
        scale.clamp(0., MAX_CORNER_SCALE)
    } else {
        1.
    };
    SCALE.store(scale.to_bits(), Ordering::Relaxed);
}

/// The scale corners are painted at (see [`set_corner_scale`]).
pub fn corner_scale() -> f32 {
    f32::from_bits(SCALE.load(Ordering::Relaxed))
}

static BORDERS: AtomicU32 = AtomicU32::new(0x3F80_0000); // 1.0
static PILLS_FOLLOW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Trek: whether pills and circles take the corner scale too (a theme with square everything),
/// rather than keeping their shape (as designed).
pub fn set_pills_follow(follow: bool) {
    PILLS_FOLLOW.store(follow, Ordering::Relaxed);
}
static SHADOWS: AtomicU32 = AtomicU32::new(0x3F80_0000); // 1.0

/// The heaviest border scale taken.
pub const MAX_BORDER_SCALE: f32 = 3.0;

fn finite_in(v: f32, hi: f32) -> f32 {
    if v.is_finite() { v.clamp(0., hi) } else { 1. }
}

/// Trek: scale every border the app paints from the next frame on, as a theme's line weight: 0
/// leaves borders out, 1 is as each element asks, up to [`MAX_BORDER_SCALE`]. A border scaled
/// below a device pixel but above none still takes one (`snap_stroke`).
pub fn set_border_scale(scale: f32) {
    BORDERS.store(finite_in(scale, MAX_BORDER_SCALE).to_bits(), Ordering::Relaxed);
}

/// The scale borders are painted at (see [`set_border_scale`]).
pub fn border_scale() -> f32 {
    f32::from_bits(BORDERS.load(Ordering::Relaxed))
}

/// Trek: how strong every shadow the app paints is from the next frame on, 0 (none, a flat look)
/// to 1 (as each element asks).
pub fn set_shadow_scale(scale: f32) {
    SHADOWS.store(finite_in(scale, 1.).to_bits(), Ordering::Relaxed);
}

/// The strength shadows are painted at (see [`set_shadow_scale`]).
pub fn shadow_scale() -> f32 {
    f32::from_bits(SHADOWS.load(Ordering::Relaxed))
}

/// `radii`, for a shape of `size`, at the current corner scale: a corner as round as half the
/// shorter side (or rounder) is a pill's or a circle's and is left alone.
pub(crate) fn scaled_corners(radii: Corners<Pixels>, size: Size<Pixels>) -> Corners<Pixels> {
    if PILLS_FOLLOW.load(Ordering::Relaxed) {
        return scaled_all_at(corner_scale(), radii, size);
    }
    scaled_corners_at(corner_scale(), radii, size)
}

/// A rounded box that hides what overflows it, as an image inside it is clipped to it: the box
/// within its borders, and the corners the borders leave there, at the current corner scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RoundedClip {
    bounds: Bounds<Pixels>,
    radii: Corners<Pixels>,
}

impl RoundedClip {
    /// The clip of a box at `bounds` with `radii` and `borders`; none for a square one.
    pub(crate) fn new(
        bounds: Bounds<Pixels>,
        radii: Corners<Pixels>,
        borders: Edges<Pixels>,
    ) -> Option<Self> {
        let radii = scaled_corners(radii.clamp_radii_for_quad_size(bounds.size), bounds.size);
        Self::within(bounds, radii, borders)
    }

    /// [`Self::new`], of corners already at their scale.
    fn within(
        bounds: Bounds<Pixels>,
        radii: Corners<Pixels>,
        borders: Edges<Pixels>,
    ) -> Option<Self> {
        let inside = |r: Pixels, a: Pixels, b: Pixels| (r - a.min(b)).max(Pixels(0.));
        let radii = Corners {
            top_left: inside(radii.top_left, borders.top, borders.left),
            top_right: inside(radii.top_right, borders.top, borders.right),
            bottom_right: inside(radii.bottom_right, borders.bottom, borders.right),
            bottom_left: inside(radii.bottom_left, borders.bottom, borders.left),
        };
        if radii == Corners::default() {
            return None;
        }
        let mut max = bounds.bottom_right();
        max.x -= borders.right;
        max.y -= borders.bottom;
        let mut min = bounds.origin;
        min.x += borders.left;
        min.y += borders.top;
        Some(Self {
            bounds: Bounds::from_corners(min, max),
            radii,
        })
    }

    /// `radii`, of an image shown at `shown`, with each corner that sits in this box's own (to a
    /// pixel) at least as round as that. An image elsewhere in the box keeps its corners.
    pub(crate) fn round(&self, radii: Corners<Pixels>, shown: Bounds<Pixels>) -> Corners<Pixels> {
        let near = |a: Pixels, b: Pixels| (a - b).abs() <= Pixels(1.);
        let left = near(shown.left(), self.bounds.left());
        let right = near(shown.right(), self.bounds.right());
        let top = near(shown.top(), self.bounds.top());
        let bottom = near(shown.bottom(), self.bounds.bottom());
        let one = |there: bool, own: Pixels, clip: Pixels| if there { own.max(clip) } else { own };
        Corners {
            top_left: one(top && left, radii.top_left, self.radii.top_left),
            top_right: one(top && right, radii.top_right, self.radii.top_right),
            bottom_right: one(bottom && right, radii.bottom_right, self.radii.bottom_right),
            bottom_left: one(bottom && left, radii.bottom_left, self.radii.bottom_left),
        }
    }
}

/// `radii` at `scale`, pills and circles too: each no rounder than half the shorter side first.
fn scaled_all_at(scale: f32, radii: Corners<Pixels>, size: Size<Pixels>) -> Corners<Pixels> {
    if scale == 1. {
        return radii;
    }
    let half = size.width.min(size.height) / 2.;
    let one = |r: Pixels| (r.min(half) * scale).min(half);
    Corners {
        top_left: one(radii.top_left),
        top_right: one(radii.top_right),
        bottom_right: one(radii.bottom_right),
        bottom_left: one(radii.bottom_left),
    }
}

fn scaled_corners_at(scale: f32, radii: Corners<Pixels>, size: Size<Pixels>) -> Corners<Pixels> {
    if scale == 1. {
        return radii;
    }
    let half = size.width.min(size.height) / 2.;
    let one = |r: Pixels| {
        if r >= half - Pixels(0.5) {
            r
        } else {
            (r * scale).min(half)
        }
    };
    Corners {
        top_left: one(radii.top_left),
        top_right: one(radii.top_right),
        bottom_right: one(radii.bottom_right),
        bottom_left: one(radii.bottom_left),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{point, px, size};

    #[test]
    fn an_image_is_rounded_where_it_fills_a_rounded_boxs_corner() {
        let at = |x: f32, y: f32, w: f32, h: f32| Bounds::new(point(px(x), px(y)), size(px(w), px(h)));
        let tile = at(10., 10., 100., 60.);
        let clip = RoundedClip::within(tile, Corners::all(px(12.)), Edges::all(px(1.))).unwrap();
        let square = Corners::all(px(0.));
        // Filling it, inside its border: the border's inner corners.
        assert_eq!(clip.round(square, at(11., 11., 98., 58.)), Corners::all(px(11.)));
        // One rounder already stays so.
        let round = Corners::all(px(20.));
        assert_eq!(clip.round(round, at(11., 11., 98., 58.)), round);
        // Along the top only (a cover over a card's words): its two top corners.
        let top = clip.round(square, at(11., 11., 98., 30.));
        assert_eq!((top.top_left, top.top_right), (px(11.), px(11.)));
        assert_eq!((top.bottom_left, top.bottom_right), (px(0.), px(0.)));
        // Away from every corner, and in a square box: as it was.
        assert_eq!(clip.round(square, at(30., 20., 40., 30.)), square);
        assert_eq!(RoundedClip::within(tile, square, Edges::all(px(1.))), None);
    }

    #[test]
    fn cards_follow_the_scale_and_pills_keep_their_shape() {
        let card = size(px(300.), px(120.));
        let r = Corners::all(px(12.));
        assert_eq!(scaled_corners_at(1., r, card), r);
        assert_eq!(scaled_corners_at(0., r, card), Corners::all(px(0.)));
        assert_eq!(scaled_corners_at(0.5, r, card), Corners::all(px(6.)));
        // A softer scale never rounds past half the shorter side.
        let chip = size(px(80.), px(20.));
        assert_eq!(
            scaled_corners_at(2., Corners::all(px(8.)), chip),
            Corners::all(px(10.))
        );
        // A pill (radius at or past half its height) and a dot stay round.
        let pill = Corners::all(px(9999.));
        assert_eq!(scaled_corners_at(0., pill, chip), pill);
        let dot = size(px(8.), px(8.));
        assert_eq!(
            scaled_corners_at(0., Corners::all(px(4.)), dot),
            Corners::all(px(4.))
        );
    }

    #[test]
    fn the_scale_is_kept_in_range() {
        set_corner_scale(f32::NAN);
        assert_eq!(corner_scale(), 1.);
        set_corner_scale(9.);
        assert_eq!(corner_scale(), MAX_CORNER_SCALE);
        set_corner_scale(1.);
    }
}
