//! Muse among the bots (`trek_core::bots::muse`): its own page, so there's nothing to connect and
//! no key. Its chat is drawn by `crate::bots::muse`.

use super::Workspace;
use gpui_kit::Context;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use trek_core::bots::{Bot, Platform, profiles};

impl Workspace {
    /// The bot that's Muse, if it was added.
    pub fn muse_bot(&self) -> Option<&Bot> {
        self.bots.bots.iter().find(|b| b.platform == Platform::Muse)
    }

    /// Add Muse, or find the one that's here: there's one per person.
    pub fn bot_add_muse(&mut self, cx: &mut Context<Self>) -> anyhow::Result<String> {
        self.bots_ensure(cx);
        if let Some(b) = self.muse_bot() {
            return Ok(b.id.clone());
        }
        let name = Platform::Muse.label();
        let id = self.bot_add(Platform::Muse, "", None, None, name, None, cx)?;
        if let Some(b) = self.bot_mut(&id) {
            b.detail = "muse.ai".into();
        }
        self.bots_save();
        Ok(id)
    }

    /// Put Muse's page at `url` (a check's fixture), where Trek's data is isolated
    /// (`muse::home`).
    #[cfg(any(test, feature = "test-support", feature = "shots"))]
    pub fn muse_demo(&mut self, url: &str, cx: &mut Context<Self>) -> anyhow::Result<String> {
        let id = self.bot_add_muse(cx)?;
        if let Some(b) = self.bot_mut(&id) {
            b.endpoint = Some(url.trim().to_string()).filter(|u| !u.is_empty());
        }
        self.bots_save();
        self.select_bot(Some(id.clone()), cx);
        Ok(id)
    }
}

/// Seconds each try at deleting a removed bot's browser data gets: a page of it on screen when it
/// was removed takes a moment to close.
const PROFILE_TRIES: [u64; 5] = [1, 3, 10, 30, 120];

impl Workspace {
    /// Delete the browser data of bots that were removed (`bots::profiles`): tried a few times,
    /// and again at Trek's next start.
    pub(super) fn bot_profiles_go(&mut self, cx: &mut Context<Self>) {
        for bot in profiles::left() {
            cx.spawn(async move |_, cx| {
                let gone = Arc::new(AtomicBool::new(false));
                for wait in PROFILE_TRIES {
                    let answer = gone.clone();
                    crate::panels::browser::remove_bot_profile(&bot, move |gone| {
                        if gone {
                            answer.store(true, Ordering::Relaxed);
                        }
                    });
                    (cx.background_executor())
                        .timer(Duration::from_secs(wait))
                        .await;
                    if gone.load(Ordering::Relaxed) {
                        profiles::gone(&bot);
                        return;
                    }
                }
            })
            .detach();
        }
    }
}
