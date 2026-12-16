//! Browser profiles of bots that were removed, until they're gone. A system's web view won't let a
//! profile be deleted while it has it open, which can be until Trek quits (it's emptied meanwhile,
//! where it can be), so deleting it is tried again at Trek's next start. Their ids are kept in
//! `bots/profiles-left.json`.

use std::path::PathBuf;

fn path() -> PathBuf {
    super::store::dir().join("profiles-left.json")
}

/// The removed bots whose profile is still to go.
pub fn left() -> Vec<String> {
    std::fs::read(path())
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn save(left: &[String]) {
    let saved = if left.is_empty() {
        std::fs::remove_file(path()).or_else(|e| match e.kind() {
            std::io::ErrorKind::NotFound => Ok(()),
            _ => Err(e),
        })
    } else {
        std::fs::create_dir_all(super::store::dir())
            .and_then(|_| std::fs::write(path(), serde_json::to_vec(left).unwrap_or_default()))
    };
    if let Err(e) = saved {
        tracing::warn!("couldn't note a removed bot's browser data: {e}");
    }
}

/// `bot` was removed: its profile is to go.
pub fn forget(bot: &str) {
    let mut left = left();
    if !left.iter().any(|b| b == bot) {
        left.push(bot.to_string());
        save(&left);
    }
}

/// `bot`'s profile is gone.
pub fn gone(bot: &str) {
    let mut left = left();
    let before = left.len();
    left.retain(|b| b != bot);
    if left.len() != before {
        save(&left);
    }
}
