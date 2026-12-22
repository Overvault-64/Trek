//! What a turn made in Paper (the Mac's `paper_card`), beside the one line that says it
//! ([`super::ItemBody::Notice`]'s `paper`): the frames it created or changed, each with its
//! picture's path on the computer, fetched with `media`. An app from before it shows the line.

use serde::{Deserialize, Serialize};

/// The most frames a card carries.
pub const MAX_PAPER_FRAMES: usize = 24;

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PaperShown {
    /// The Paper file, its name, and the page its first frame is on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_id: Option<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub frames: Vec<PaperFrame>,
    /// Paper is still being asked for the frames.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub loading: bool,
    /// Why there are no pictures.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
    #[serde(skip_serializing_if = "super::cards::is_zero")]
    pub created_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PaperFrame {
    pub id: String,
    pub name: String,
    pub width: u32,
    pub height: u32,
    /// Its picture's file on the computer, absolute: a `media` path.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shot: Option<String>,
}
