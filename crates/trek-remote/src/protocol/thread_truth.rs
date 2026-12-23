//! What a thread read from elsewhere needs to say the same as it does at home: a turn's diffs
//! (feature `turn_diff`), and a tool's whole output (feature `tool_output`).
//!
//! A tool item carries the end of its output ([`super::MAX_TOOL_OUTPUT`]) and, when that isn't all
//! of it, how long the whole is (`output_len`): the rest goes only when someone opens the row and
//! asks. A `changes` item lists what a turn changed; `turn_diff` reads one of those files as the
//! turn left it, whatever happened to it since. Both answer from what the computer recorded: a
//! path that isn't in the turn's list is refused.
//!
//! An older Mac lists neither feature and sends no `output_len`: the row says its output is only
//! the end, and that the computer needs an update.

use serde::{Deserialize, Serialize};

/// The first Trek that answers `turn_diff` and `tool_output`.
pub const THREAD_TRUTH_SINCE: &str = "0.4.84";

/// The most `tool_output` sends of one call's output: its end.
pub const TOOL_OUTPUT_LIMIT: usize = 256 << 10;

/// `turn_diff`: what one turn did to one file. Answered with `git_diff`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnDiffRequest {
    pub thread_id: String,
    /// The turn's `changes` item.
    pub item_id: String,
    /// One of that item's files, by its `path`. Any other is refused.
    pub path: String,
}

/// `tool_output`: the output of one tool call in a thread, or of one its sub-agent made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolOutputRequest {
    pub thread_id: String,
    pub call_id: String,
}

/// The reply to `tool_output`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ToolOutput {
    /// As asked.
    pub thread_id: String,
    pub call_id: String,
    /// All of it, or its last [`TOOL_OUTPUT_LIMIT`] bytes.
    #[serde(default)]
    pub output: String,
    /// The whole output's length in bytes: more than `output` holds when only its end came.
    #[serde(default)]
    pub total: u64,
}
