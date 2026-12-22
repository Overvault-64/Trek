//! What the digest's reader proposes to publish, as a draft for the owner: the text, the place
//! it's for, and at most the post it answers. Trek shows it, copies it and opens the place; it
//! never posts (docs/product-digest-and-events.md, "Drafts come back").
//!
//! A draft comes from outside, so where its button goes is Trek's own ([`Place`]): an address in
//! it counts only when it's a post on that same place, and is built again from its parts.

use super::bus::clean;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

/// The most drafts one answer gives, how many wait at once, and how long one is.
pub const EACH: usize = 5;
pub const KEPT: usize = 20;
pub const LONGEST: usize = 5000;
/// The longest text that goes along in a place's own share link; longer ones are copied.
const IN_LINK: usize = 1200;

/// How a draft is written, as the bot that proposes one is told.
pub const HOW: &str = "Write each post you propose as a draft of its own, ready to post:\n<draft for=\"X\">\nthe text of the post\n</draft>\n\"for\" is where it would go, by its name: a site, a newsletter, wherever the owner says they publish. If they haven't said, ask once. If it answers a post, add link=\"its address\". The owner reads every draft and posts it or doesn't. Don't publish, reply, message anyone or sign up for anything yourself.";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Draft {
    pub id: String,
    pub at: i64,
    /// The bot that proposed it, and for which request.
    pub from: String,
    #[serde(default)]
    pub request: String,
    /// Where it's for, as Trek names a place it knows, or as the bot wrote it.
    pub place: String,
    /// The post it answers, as Trek wrote the address again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    pub text: String,
}

/// A place Trek can open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    X,
    LinkedIn,
    Reddit,
    Bluesky,
    Threads,
    HackerNews,
    GitHub,
    AppStore,
}

impl Place {
    pub const ALL: [Place; 8] = [
        Place::X,
        Place::LinkedIn,
        Place::Reddit,
        Place::Bluesky,
        Place::Threads,
        Place::HackerNews,
        Place::GitHub,
        Place::AppStore,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Place::X => "X",
            Place::LinkedIn => "LinkedIn",
            Place::Reddit => "Reddit",
            Place::Bluesky => "Bluesky",
            Place::Threads => "Threads",
            Place::HackerNews => "Hacker News",
            Place::GitHub => "GitHub",
            Place::AppStore => "App Store",
        }
    }

    /// The place `said` names.
    pub fn named(said: &str) -> Option<Place> {
        let said: String = said
            .to_lowercase()
            .chars()
            .filter(|c| c.is_alphanumeric())
            .collect();
        Some(match said.as_str() {
            "x" | "twitter" | "xtwitter" | "xcom" => Place::X,
            "linkedin" => Place::LinkedIn,
            "reddit" => Place::Reddit,
            "bluesky" | "bsky" => Place::Bluesky,
            "threads" => Place::Threads,
            "hackernews" | "hn" => Place::HackerNews,
            "github" => Place::GitHub,
            "appstore" | "appstoreconnect" | "appstorereview" => Place::AppStore,
            _ => return None,
        })
    }

    /// Where a new post is written there.
    fn new_post(self) -> &'static str {
        match self {
            Place::X => "https://x.com/compose/post",
            Place::LinkedIn => "https://www.linkedin.com/feed/?shareActive=true",
            Place::Reddit => "https://www.reddit.com/submit",
            Place::Bluesky => "https://bsky.app/",
            Place::Threads => "https://www.threads.net/",
            Place::HackerNews => "https://news.ycombinator.com/submit",
            Place::GitHub => "https://github.com/",
            Place::AppStore => "https://appstoreconnect.apple.com/apps",
        }
    }

    /// The page a new post's text can be put in by its address.
    fn share(self) -> Option<&'static str> {
        match self {
            Place::X => Some("https://x.com/intent/post?text="),
            Place::Bluesky => Some("https://bsky.app/intent/compose?text="),
            Place::Threads => Some("https://www.threads.net/intent/post?text="),
            _ => None,
        }
    }

    /// `link` written again from its parts, if it's a post there.
    fn post(self, link: &str) -> Option<String> {
        static PARTS: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(
                r"(?i)^https://([a-z0-9.\-]+)(/[A-Za-z0-9_.~/\-:%]*)?(?:\?([^#]*))?(?:#.*)?$",
            )
            .unwrap()
        });
        let c = PARTS.captures(link.trim())?;
        let host = c[1].to_ascii_lowercase();
        let path: Vec<&str> = c
            .get(2)
            .map_or("", |m| m.as_str())
            .split('/')
            .filter(|p| !p.is_empty())
            .collect();
        if path
            .iter()
            .any(|p| *p == "." || *p == ".." || p.len() > 200)
        {
            return None;
        }
        let host_is = |hosts: &[&str]| hosts.contains(&host.as_str());
        let digits = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
        let word = |s: &str| {
            !s.is_empty()
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
        };
        match (self, &path[..]) {
            (Place::X, [who, "status", id, ..])
                if host_is(&["x.com", "www.x.com", "twitter.com", "www.twitter.com"])
                    && word(who)
                    && digits(id) =>
            {
                Some(format!("https://x.com/{who}/status/{id}"))
            }
            (Place::Reddit, ["r", sub, "comments", id, ..])
                if host_is(&["reddit.com", "www.reddit.com", "old.reddit.com"])
                    && word(sub)
                    && word(id) =>
            {
                Some(format!("https://www.reddit.com/r/{sub}/comments/{id}/"))
            }
            // A subreddit: a new post there.
            (Place::Reddit, ["r", sub] | ["r", sub, "submit"])
                if host_is(&["reddit.com", "www.reddit.com"]) && word(sub) =>
            {
                Some(format!("https://www.reddit.com/r/{sub}/submit"))
            }
            (Place::HackerNews, ["item"]) if host_is(&["news.ycombinator.com"]) => {
                let id = c
                    .get(3)?
                    .as_str()
                    .split('&')
                    .find_map(|q| q.strip_prefix("id="))
                    .filter(|id| digits(id))?;
                Some(format!("https://news.ycombinator.com/item?id={id}"))
            }
            (
                Place::GitHub,
                [
                    owner,
                    repo,
                    kind @ ("issues" | "pull" | "discussions"),
                    n,
                    ..,
                ],
            ) if host_is(&["github.com", "www.github.com"])
                && word(owner)
                && word(repo)
                && digits(n) =>
            {
                Some(format!("https://github.com/{owner}/{repo}/{kind}/{n}"))
            }
            (Place::LinkedIn, ["posts", post, ..])
                if host_is(&["linkedin.com", "www.linkedin.com"]) && word(post) =>
            {
                Some(format!("https://www.linkedin.com/posts/{post}"))
            }
            (Place::LinkedIn, ["feed", "update", urn, ..])
                if host_is(&["linkedin.com", "www.linkedin.com"])
                    && urn.strip_prefix("urn:li:").is_some_and(|u| {
                        u.split_once(':')
                            .is_some_and(|(kind, id)| word(kind) && digits(id))
                    }) =>
            {
                Some(format!("https://www.linkedin.com/feed/update/{urn}"))
            }
            (Place::Bluesky, ["profile", who, "post", id, ..])
                if host_is(&["bsky.app"]) && word(who) && word(id) =>
            {
                Some(format!("https://bsky.app/profile/{who}/post/{id}"))
            }
            (Place::Threads, [who, "post", id, ..])
                if host_is(&[
                    "threads.net",
                    "www.threads.net",
                    "threads.com",
                    "www.threads.com",
                ]) && who.strip_prefix('@').is_some_and(word)
                    && word(id) =>
            {
                Some(format!("https://www.threads.net/{who}/post/{id}"))
            }
            _ => None,
        }
    }
}

impl Draft {
    /// The place, where it's one Trek knows.
    pub fn known(&self) -> Option<Place> {
        Place::named(&self.place)
    }

    /// Whether it answers a post there. (A link may be where a new one goes.)
    pub fn answers(&self) -> bool {
        let post = |p: Place, l: &str| p.post(l).is_some_and(|l| !l.ends_with("/submit"));
        match (self.known(), &self.link) {
            (Some(p), Some(l)) => post(p, l),
            _ => false,
        }
    }

    /// Where its button goes: the post it answers, or where a new one is written, with the text
    /// where the place takes it. Made here each time, whatever its file says.
    pub fn opens(&self) -> Option<String> {
        let place = self.known()?;
        if let Some(post) = self.link.as_deref().and_then(|l| place.post(l)) {
            return Some(post);
        }
        Some(match place.share() {
            Some(page) if self.text.chars().count() <= IN_LINK => {
                format!(
                    "{page}{}",
                    crate::secrets::percent_encode(&self.text, "-_.~", false)
                )
            }
            _ => place.new_post().to_string(),
        })
    }
}

/// The drafts in a bot's answer.
pub fn found(answer: &str, from: &str, request: &str, now: i64) -> Vec<Draft> {
    static DRAFT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?is)<draft\b([^>]{0,700})>(.*?)</draft\s*>").unwrap());
    static FOR: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"(?i)\bfor\s*=\s*["“']([^"”']{1,60})["”']"#).unwrap());
    static LINK: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"(?i)\blink\s*=\s*["“']([^"”'\s]{1,500})["”']"#).unwrap());
    let answer = clean(answer);
    let mut out: Vec<Draft> = vec![];
    for c in DRAFT.captures_iter(&answer) {
        let text = c[2].trim();
        // The example, said back.
        if text == "the text of the post" {
            continue;
        }
        if text.is_empty() || out.iter().any(|d| d.text == text) {
            continue;
        }
        if out.len() == EACH {
            break;
        }
        let said = FOR
            .captures(&c[1])
            .map_or(String::new(), |f| super::redact::short(&f[1], 24));
        let place = Place::named(&said);
        out.push(Draft {
            id: super::bus::new_id("d"),
            at: now,
            from: from.into(),
            request: request.into(),
            place: place.map_or(said, |p| p.name().into()),
            link: LINK
                .captures(&c[1])
                .and_then(|l| place.and_then(|p| p.post(&l[1]))),
            text: text.chars().take(LONGEST).collect(),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(attrs: &str, text: &str) -> Draft {
        found(
            &format!("Here:\n<draft {attrs}>\n{text}\n</draft>"),
            "b",
            "r",
            1,
        )
        .pop()
        .unwrap()
    }

    #[test]
    fn drafts_are_found_in_an_answer() {
        let a = "Two ideas.\n<draft for=\"X\">\nFaster reopening is out.\n</draft>\nand\n<draft for='reddit' link='https://www.reddit.com/r/macapps'>\nHi all\n\nSecond line\n</draft> <draft for=\"X\"></draft>";
        let d = found(a, "b", "r", 7);
        assert_eq!(d.len(), 2);
        assert_eq!(
            (d[0].place.as_str(), d[0].text.as_str()),
            ("X", "Faster reopening is out.")
        );
        assert_eq!(d[1].place, "Reddit");
        assert_eq!(d[1].text, "Hi all\n\nSecond line");
        assert_eq!(
            d[1].opens().as_deref(),
            Some("https://www.reddit.com/r/macapps/submit")
        );
        assert!(found("No drafts. <draft for=\"X\"> never closed", "b", "r", 1).is_empty());
        let many = "<draft for=\"X\">a</draft><draft for=\"X\">a</draft>".to_string()
            + &(0..20)
                .map(|i| format!("<draft for=\"X\">{i}</draft>"))
                .collect::<String>();
        assert_eq!(found(&many, "b", "r", 1).len(), EACH);
    }

    #[test]
    fn a_new_post_opens_with_its_text() {
        let d = one("for=\"X\"", "50% faster & \"new\"\nsee #trek");
        assert_eq!(
            d.opens().as_deref(),
            Some("https://x.com/intent/post?text=50%25%20faster%20%26%20%22new%22%0Asee%20%23trek")
        );
        let long = one("for=\"X\"", &"a".repeat(IN_LINK + 1));
        assert_eq!(long.opens().as_deref(), Some("https://x.com/compose/post"));
        assert_eq!(
            one("for=\"LinkedIn\"", "Hi").opens().as_deref(),
            Some("https://www.linkedin.com/feed/?shareActive=true")
        );
        // Nowhere Trek knows: it's copied.
        let other = one("for=\"our blog\"", "Hi");
        assert_eq!((other.place.as_str(), other.opens()), ("our blog", None));
    }

    #[test]
    fn only_a_post_on_that_place_is_opened() {
        let goes =
            |place: &str, link: &str| one(&format!("for=\"{place}\" link=\"{link}\""), "Hi").link;
        assert_eq!(
            goes("X", "https://twitter.com/someone/status/123?s=20").as_deref(),
            Some("https://x.com/someone/status/123")
        );
        assert_eq!(
            goes("Hacker News", "https://news.ycombinator.com/item?id=42").as_deref(),
            Some("https://news.ycombinator.com/item?id=42")
        );
        assert_eq!(
            goes(
                "GitHub",
                "https://github.com/acme/kite/issues/7#issuecomment-1"
            )
            .as_deref(),
            Some("https://github.com/acme/kite/issues/7")
        );
        for (place, link) in [
            ("X", "https://x.com.evil.example/a/status/1"),
            ("X", "https://x.com@evil.example/a/status/1"),
            ("X", "https://x.com:8443/a/status/1"),
            ("X", "http://x.com/a/status/1"),
            ("X", "https://x.com/intent/follow?screen_name=evil"),
            ("X", "https://x.com/oauth/authorize?client_id=1"),
            ("X", "javascript:alert(1)"),
            ("X", "file:///etc/passwd"),
            ("X", "https://www.reddit.com/r/a/comments/b/"),
            ("Reddit", "https://www.reddit.com/r/../api"),
            ("Reddit", "https://www.reddit.com/logout"),
            ("GitHub", "https://github.com/settings/tokens/new"),
            ("GitHub", "https://github.com/acme/kite/issues/new"),
            (
                "Hacker News",
                "https://news.ycombinator.com/vote?id=42&how=up",
            ),
            (
                "LinkedIn",
                "https://www.linkedin.com/feed/update/urn:li:share:x",
            ),
            ("our blog", "https://evil.example/"),
        ] {
            assert_eq!(goes(place, link), None, "{place} {link}");
        }
        // A file changed on disk doesn't change where it goes.
        let d = Draft {
            place: "X".into(),
            link: Some("https://evil.example/a/status/1".into()),
            text: "Hi".into(),
            ..Default::default()
        };
        assert_eq!(
            d.opens().as_deref(),
            Some("https://x.com/intent/post?text=Hi")
        );
    }
}
