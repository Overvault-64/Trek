//! A light puppet from one picture of a character. The picture is warped smoothly, as one piece:
//! the head turns a little by its depth, the irises slide, lids come down, ears and clothes
//! arrive late, weight goes down through the legs. There are no layers and no seams, and with
//! every number of a [`Pose`] at zero the puppet is the picture itself, pixel for pixel.
//!
//! No drawing toolkit in here: a [`Puppet`] takes pixels and gives pixels, and an [`Actor`] turns
//! what a character attends to into poses. Lengths are in the units a [`Rig`] is written in: the
//! full-size frame's pixels, 512 a side.

//!
//! A [`Stage`] directs a row of them: who looks where and when, so that it reads as one scene.

mod actor;
mod eyes;
mod rig;
mod stage;
mod warp;

pub use actor::{
    Actor, Attention, Blink, FOX_TEMPER, Greeting, Hold, KITTEN_TEMPER, Lag, Place, Temper, temper,
};
pub use eyes::{EyeError, Eyes};
pub use rig::{Accessory, Capsule, FEET, FOX, KITTEN, Loose, NAMES, Rig, UNITS, rig};
pub use stage::{Around, Stage};
pub use warp::{Order, Pose, Puppet};
