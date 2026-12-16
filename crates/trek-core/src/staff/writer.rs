//! Where the staff's files are written: in the order asked, off the window's thread, as both the
//! state ([`super::bus::save`]) and the trail ([`super::trail::append`]) seal what they write in
//! the Keychain, which may take seconds. Reading either waits for what was asked to be written
//! first. It's the thread every log of Trek's is written on.

pub use crate::keychain::later::{push as later, settle as flush, settle_within as flush_within};
