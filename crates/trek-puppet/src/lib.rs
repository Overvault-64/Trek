//! A light puppet from one picture of a character. The picture is warped smoothly, as one piece:
//! the head turns a little by its depth, the irises slide, lids come down, ears and clothes
//! arrive late, weight goes down through the legs. There are no layers and no seams, and with
//! every number of a [`Pose`] at zero the puppet is the picture itself, pixel for pixel.
//!
//! No drawing toolkit in here: a [`Puppet`] takes pixels and gives pixels, and an [`Actor`] turns
//! what a character attends to into poses. Lengths are in the units a [`Rig`] is written in: the
//! full-size frame's pixels, 512 a side.

mod actor;
mod eyes;
mod rig;
mod warp;

pub use actor::{Actor, Attention, Blink, FOX_TEMPER, Hold, KITTEN_TEMPER, Lag, Place, Temper};
pub use eyes::{EyeError, Eyes};
pub use rig::{Accessory, Capsule, FEET, FOX, KITTEN, Rig, UNITS};
pub use warp::{Order, Pose, Puppet};
