//! The checkout the user opened from Shop's card (`workspace::shop`): a tab that's theirs alone.
//!
//! The user types their address and card there, and may be signed in to Shop Pay, where one click
//! buys. So no agent acts in the Browser while that tab is in front, an agent isn't shown it, and
//! it's no place for one to switch to. In a tab of its own an agent can't work on the same
//! checkout either: not on the pages the user's tab is at while it's open, and on that shop's
//! checkout pages never again while Trek runs.

use super::*;

/// What an agent hears while the user is at a checkout.
pub(super) const AT_CHECKOUT: &str = "The user is at a checkout in the Browser, which is theirs alone: no browser tool works until they're done there. End your turn, or go on with something else.";
/// What it hears of a checkout's pages, and of the tab.
pub(super) const THEIRS: &str = "This is a shop's checkout that the user opened to pay for themselves. Agents can't read it or act on it.";

/// The checkouts' tabs, and the shops they're at.
#[derive(Debug, Default)]
pub(super) struct Checkouts {
    tabs: HashSet<u64>,
    /// Every host those tabs have been at, for as long as Trek runs.
    hosts: HashSet<String>,
    /// The hosts an agent has run a script at.
    scripted: HashSet<String>,
}

impl Checkouts {
    pub(super) fn add(&mut self, tab: u64, url: &str) -> bool {
        self.tabs.insert(tab);
        self.went(tab, url)
    }

    pub(super) fn holds(&self, tab: u64) -> bool {
        self.tabs.contains(&tab)
    }

    /// Tab `tab` is at `url` now. Whether a checkout came to a host where an agent's script may
    /// be running still (`BrowserPanel::checkout_went` ends it).
    pub(super) fn went(&mut self, tab: u64, url: &str) -> bool {
        if !self.holds(tab) {
            return false;
        }
        let Some(host) = host_of(url).map(|h| h.to_ascii_lowercase()) else {
            return false;
        };
        self.hosts.insert(host.clone()) && self.scripted.contains(&host)
    }

    /// An agent is about to run a script in a page at `url`.
    pub(super) fn script_ran(&mut self, url: &str) {
        if let Some(host) = host_of(url) {
            self.scripted.insert(host.to_ascii_lowercase());
        }
    }

    /// Whether a script at the host of `checkout` could be in a page at `url`: one there, or one
    /// with no address of its own (a blank window its opener writes in).
    fn within_reach(checkout: &str, url: &str) -> bool {
        match (host_of(checkout), host_of(url)) {
            (Some(c), Some(u)) => c.eq_ignore_ascii_case(&u),
            _ => true,
        }
    }

    pub(super) fn closed(&mut self, tab: u64) {
        self.tabs.remove(&tab);
    }

    /// Whether `url`, in a tab of an agent's, is a page of a checkout the user opened: anything at
    /// its shop while their tab is open, and the shop's checkout pages after that.
    pub(super) fn covers(&self, url: &str) -> bool {
        let Some(host) = host_of(url) else {
            return false;
        };
        if !self.hosts.contains(&host.to_ascii_lowercase()) {
            return false;
        }
        !self.tabs.is_empty() || is_checkout_path(url)
    }

    /// Whether a checkout of the user's has been at `url`'s shop. A script there can ask the shop
    /// for its checkout's pages from any other, so agents run none there while Trek runs.
    pub(super) fn been_at(&self, url: &str) -> bool {
        host_of(url).is_some_and(|h| self.hosts.contains(&h.to_ascii_lowercase()))
    }
}

/// Whether `url`'s path is a cart's or a checkout's, however it's spelled.
fn is_checkout_path(url: &str) -> bool {
    let path = url
        .split_once("://")
        .and_then(|(_, r)| r.split_once('/'))
        .map(|(_, p)| percent_decoded(p).to_ascii_lowercase())
        .unwrap_or_default();
    path.contains("checkout") || path.starts_with("cart") || path.contains("/cart")
}

/// `text` with its `%41`s read, once and again: a server may read them twice.
fn percent_decoded(text: &str) -> String {
    let once = |text: &str| {
        let (b, mut out, mut i) = (text.as_bytes(), vec![], 0);
        while i < b.len() {
            let hex = |at: usize| b.get(at).and_then(|c| (*c as char).to_digit(16));
            match (b[i], hex(i + 1), hex(i + 2)) {
                (b'%', Some(h), Some(l)) => {
                    out.push((h * 16 + l) as u8);
                    i += 3;
                }
                (c, ..) => {
                    out.push(c);
                    i += 1;
                }
            }
        }
        String::from_utf8_lossy(&out).into_owned()
    };
    once(&once(text))
}

/// What an agent is told of a page of the user's checkout in its place: the site alone.
pub(super) const CHECKOUT_TITLE: &str = "A checkout of the user's";

impl BrowserPanel {
    /// `url` and `title` as an agent may have them: a checkout's address opens it for whoever has
    /// it, so a page of one is named by its site alone.
    pub(super) fn for_agent(&self, url: String, title: String) -> (String, String) {
        if self.checkouts.covers(&url) {
            let site = origin_of(&url).map(str::to_string).unwrap_or_default();
            return (site, CHECKOUT_TITLE.into());
        }
        (url, title)
    }

    /// Open `url`, a checkout the user said to open, in a tab of its own in front.
    pub fn open_checkout(&mut self, url: &str, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.new_tab_in(url, None, window, cx);
        if self.checkouts.add(id, url) {
            self.end_scripts_beside(url, cx);
        }
        self.editing = false;
        cx.notify();
    }

    /// Tab `tab`'s page is `url` now.
    pub(super) fn checkout_went(&mut self, tab: u64, url: &str, cx: &App) {
        if self.checkouts.went(tab, url) {
            self.end_scripts_beside(url, cx);
        }
    }

    /// A checkout of the user's came to the host of `url`, where an agent ran a script before: one
    /// still running could ask the shop for the checkout's pages. Every other page there starts
    /// afresh, and no new script runs there (`Checkouts::been_at`).
    fn end_scripts_beside(&self, url: &str, cx: &App) {
        for t in &self.tabs {
            if self.checkouts.holds(t.id) || !Checkouts::within_reach(url, &t.page.url) {
                continue;
            }
            let view = t.view.read(cx);
            let _ = match host_of(&t.page.url) {
                Some(_) => view.raw().reload(),
                None if t.page.url == "about:blank" => view.raw().load_url("about:blank"),
                None => Ok(()),
            };
        }
    }

    /// Whether the user's checkout is the page in front.
    pub(super) fn at_checkout(&self) -> bool {
        self.checkouts.holds(self.active)
    }

    /// The tab in front, for an agent to read or act on: never the user's checkout, nor a page
    /// of it in another tab.
    pub(super) fn agent_tab(&self) -> Result<&Tab, String> {
        let tab = self.active_tab().ok_or(agent::NO_TAB)?;
        if self.checkouts.holds(tab.id) {
            return Err(AT_CHECKOUT.into());
        }
        if self.checkouts.covers(&tab.page.url) {
            return Err(THEIRS.into());
        }
        Ok(tab)
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: the panel's glob of GPUI brings its own `test` attribute.
    use super::Checkouts;

    #[test]
    fn a_checkout_is_the_users_alone() {
        let mut c = Checkouts::default();
        assert!(!c.covers("https://shop.example/cart/c/1"));
        c.add(7, "https://shop.example/cart/c/1?key=x");
        c.went(7, "https://shop.app/pay");
        // Another tab's pages don't join it.
        c.went(8, "https://docs.example/");
        assert!(c.holds(7) && !c.holds(8));
        // While it's open: the shop, and where it went on to pay.
        assert!(c.covers("https://shop.example/products/mug"));
        assert!(c.covers("https://SHOP.app/"));
        assert!(!c.covers("https://docs.example/"));
        assert!(!c.covers("about:blank"));
        // After it closed: the shop can be read again, its checkout can't.
        c.closed(7);
        assert!(!c.covers("https://shop.example/products/mug"));
        for at in [
            "cart",
            "cart/c/1",
            "checkouts/cn/2",
            "en/checkout",
            "en/cart",
        ] {
            assert!(c.covers(&format!("https://shop.example/{at}")), "{at}");
        }
        // However its path is spelled; and no script of an agent's anywhere at that shop.
        assert!(c.covers("https://shop.example/%63heckout"));
        assert!(c.covers("https://shop.example/en/c%2561rt"));
        assert!(c.been_at("https://shop.example/products/mug"));
        assert!(!c.been_at("https://docs.example/"));
    }

    #[test]
    fn a_script_from_before_the_checkout_is_ended() {
        let mut c = Checkouts::default();
        c.script_ran("https://Shop.example/products/mug");
        c.script_ran("https://docs.example/");
        // Once for each host the checkout comes to, and only its own tab's moves count.
        assert!(c.add(7, "https://shop.example/cart/c/1?key=x"));
        assert!(!c.went(7, "https://shop.example/checkouts/2"));
        assert!(!c.went(7, "https://shop.app/pay"));
        assert!(!c.went(8, "https://docs.example/"));
        assert!(c.went(7, "https://docs.example/"));
        let reaches = |url| Checkouts::within_reach("https://shop.example/cart/c/1", url);
        assert!(reaches("https://SHOP.example/products/mug"));
        assert!(reaches("about:blank"));
        assert!(!reaches("https://docs.example/"));
    }
}
