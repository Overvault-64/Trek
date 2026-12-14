//! Muse, Meta's assistant at muse.ai. Meta has no API for sending one's own Muse a message, and
//! its terms rule out automated ways of using it, so Trek shows Muse's own page: the person signs
//! in, types and answers there themselves, in a browser profile of the bot's own (the app's
//! `bots/muse.rs`, `panels/browser/site.rs`). Trek never reads that page, types in it or runs a
//! script of its own for it.
//!
//! What's here is the page's address and where its links go: a link out of Muse opens in the
//! person's own browser, and signing in, which goes through Facebook and Instagram, stays.

use super::{Bot, Can, Capabilities};
use reqwest::Url;

/// Muse's page.
pub const HOME: &str = "https://muse.ai/";

const ITS_PAGE: &str = "Done on Muse's own page.";

pub const CAPABILITIES: Capabilities = Capabilities {
    list: Can::No("There's one Muse: yours."),
    threads: Can::No(ITS_PAGE),
    history: Can::No(ITS_PAGE),
    attachments: Can::No(ITS_PAGE),
    incoming: Can::No(ITS_PAGE),
    edit_name: Can::No(ITS_PAGE),
    edit_instructions: Can::No(ITS_PAGE),
    edit_model: Can::No(ITS_PAGE),
    edit_profile: Can::No(ITS_PAGE),
    pause: Can::No(ITS_PAGE),
    run_now: Can::No(ITS_PAGE),
    schedules: Can::No(ITS_PAGE),
};

/// The page `bot` opens on: Muse's, always. An isolated run (tests, the capture build) may name a
/// page of its own in the bot's endpoint; the user's Trek never reads it, so nothing that can
/// write Trek's files can put another page where Muse's should be.
pub fn home(bot: &Bot) -> String {
    bot.endpoint
        .clone()
        .filter(|_| crate::paths::isolated())
        .unwrap_or_else(|| HOME.into())
}

/// The sites Muse is on, and where its sign-in goes.
const MUSE: &[&str] = &["muse.ai"];
const META: &[&str] = &["facebook.com", "instagram.com", "meta.com", "meta.ai"];

/// Whether `host` is `site` or under it.
fn under(host: &str, site: &str) -> bool {
    host == site
        || host
            .strip_suffix(site)
            .is_some_and(|rest| rest.ends_with('.'))
}

/// A web address's host, in small letters; none for one that isn't `http` or `https`.
fn web(url: &str) -> Option<(Url, String)> {
    let url = Url::parse(url.trim()).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    let host = url.host_str()?.to_ascii_lowercase();
    Some((url, host))
}

/// Whether `url` is a page of Muse's: on `muse.ai`, over https, or on the very site of `home`.
pub fn is_muse(url: &str, home: &str) -> bool {
    let Some((url, host)) = web(url) else {
        return false;
    };
    if url.scheme() == "https" && MUSE.iter().any(|s| under(&host, s)) {
        return true;
    }
    web(home).is_some_and(|(home, _)| home.origin() == url.origin())
}

/// Whether a link to `url`, followed on a page of Muse's, leaves for the person's own browser.
/// Muse's own pages stay, and so does a sign-in, Muse's or a connector's: those have to come back
/// to this page to finish.
pub fn leaves(url: &str, home: &str) -> bool {
    let Some((parsed, host)) = web(url) else {
        return false;
    };
    if is_muse(url, home) {
        return false;
    }
    // Meta's link shims (`l.facebook.com/l.php?u=…`) are the link out itself.
    let shim = META.iter().any(|s| under(&host, s))
        && host
            .split('.')
            .next()
            .is_some_and(|first| matches!(first, "l" | "lm"));
    shim || !signs_in(&parsed, &host)
}

/// Whether `url` is a step of signing in somewhere: by its host, its path, or an OAuth request's
/// own parameters.
fn signs_in(url: &Url, host: &str) -> bool {
    const WORDS: &[&str] = &[
        "login",
        "signin",
        "signup",
        "oauth",
        "oauth2",
        "auth",
        "authorize",
        "sso",
        "consent",
        "checkpoint",
        "recover",
        "accounts",
    ];
    let word = |part: &str| {
        let part = part.to_ascii_lowercase().replace(['-', '_'], "");
        let part = part.split('.').next().unwrap_or_default();
        WORDS.contains(&part)
    };
    host.split('.').next().is_some_and(word)
        || url.path().split('/').any(word)
        || url.query_pairs().any(|(k, _)| {
            matches!(
                k.as_ref(),
                "client_id" | "redirect_uri" | "request_uri" | "redirect_url"
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_out_of_muse_leave_and_its_own_pages_and_sign_ins_stay() {
        for out in [
            "https://example.com/article?utm=1",
            "http://news.example/",
            "https://l.facebook.com/l.php?u=https%3A%2F%2Fexample.com%2F&h=x",
            "https://www.instagram.com/p/abc/",
            "https://www.facebook.com/some.page",
            // Names that only look like Muse's.
            "https://muse.ai.example.com/",
            "https://notmuse.ai/",
            "https://example.com/?next=https://muse.ai/",
            // Muse is on https alone.
            "http://muse.ai/chat",
        ] {
            assert!(leaves(out, HOME), "{out}");
        }
        for stays in [
            HOME,
            "https://www.muse.ai/chat/1",
            "https://www.facebook.com/login.php?next=https%3A%2F%2Fmuse.ai",
            "https://www.facebook.com/v22.0/dialog/oauth?client_id=1&redirect_uri=https%3A%2F%2Fmuse.ai%2Fcb",
            "https://www.instagram.com/accounts/login/",
            "https://auth.meta.com/",
            "https://accounts.google.com/o/oauth2/v2/auth?client_id=x&redirect_uri=y",
            "https://slack.com/oauth/v2/authorize?client_id=x",
            // Nothing a browser would open.
            "mailto:a@example.com",
            "about:blank",
            "javascript:void(0)",
            "",
        ] {
            assert!(!leaves(stays, HOME), "{stays}");
        }
    }

    #[test]
    fn only_muses_own_pages_count_as_muse() {
        assert!(is_muse("https://muse.ai/chat?x=1", HOME));
        assert!(is_muse("https://MUSE.ai", HOME));
        assert!(!is_muse("https://muse.ai@example.com/", HOME));
        assert!(!is_muse("https://www.facebook.com/login", HOME));
        assert!(!is_muse("trek://newtab/", HOME));
        // A check's own page, by its whole origin.
        let fixture = "http://127.0.0.1:8123/";
        assert!(is_muse("http://127.0.0.1:8123/chat", fixture));
        assert!(!is_muse("http://127.0.0.1:8124/chat", fixture));
    }
}
