//! Saved passwords in the Browser (macOS): Trek offers to fill the passwords it keeps
//! (`trek_passkeys::vault`) and to save the ones the user signs in with.
//!
//! `passwords.js` runs in a content world of Trek's own (`TrekPasswords`), the only place its
//! native handler (`trekPasswords`) exists, in the top frame only: it says when the page has a
//! sign-in's fields, and what the user sent. The origin of every message is WebKit's
//! (`WKFrameInfo`), and a frame's messages are dropped, so a password is never offered to, or
//! taken from, a frame of any origin.
//!
//! Nothing is filled by itself. When Trek keeps a password the page may take
//! (`vault::fills`: the exact origin, or the same site over https), a key shows in the toolbar
//! (`browser-password-offer`); pressing it opens Trek's bar with the accounts, and the one picked
//! is filled after Touch ID or the account password confirms it, and only if the page is still
//! at the origin it was offered for. The toolbar and the bar are Trek's own: a page can't see or
//! press them, and neither can an agent's browser tools. While a password Trek filled is in a
//! page, an agent's `browser_eval` there asks the user every time, whatever the thread's access
//! (`agent.rs`).
//!
//! An agent may ask Trek to fill one field (`browser_fill_secret`, `agent_fill` here): a login of
//! this vault, or a password manager's reference (`workspace::secret_use`). It goes the same way,
//! after the user's yes, and the agent never reads it.
//!
//! A script an agent ran in a page could leave a listener for what Trek fills in later, or reach
//! from its tab into a window of the same site that the page opened (or was opened by). So a page
//! is filled only when no agent's script has run in it, nor in another tab of its site since it
//! loaded ([`State::reached_by_script`]). A window the page opened is reached through it for as
//! long as it's open, so while a script has run in any of them, only one left alone and loaded
//! afresh is filled ([`Taint`]). What a script left in the site's own storage Trek can't see: the
//! card for an agent's fill says that one ran there ([`script_ran_at`]), and no grant covers it.
//!
//! After the user sends a password Trek doesn't keep (or keeps another for that account), the
//! bar offers to save or update it. Not while an agent is driving the Browser: what it types is
//! the agent's, not the user's to keep.

use super::BrowserPanel;
use super::passkeys::{BAR_HEIGHT, BAR_SETTLES};
use crate::assets::Lucide;
use crate::scale::{text, to_rems};
use block2::{Block, RcBlock};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Icon, Selectable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::*;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{DefinedClass as _, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_foundation::{NSDictionary, NSError, NSString};
use objc2_web_kit::{
    WKContentWorld, WKScriptMessage, WKScriptMessageHandlerWithReply, WKUserContentController,
    WKUserScript, WKUserScriptInjectionTime,
};
use serde_json::Value;
#[cfg(feature = "shots")]
use serde_json::json;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use trek_passkeys::vault::{Entry, Fill, Saved, Vault};
use wry::WebViewExtMacOS as _;
use zeroize::Zeroizing;

const JS: &str = include_str!("passwords.js");
const WORLD: &str = "TrekPasswords";
const HANDLER: &str = "trekPasswords";

/// How long a sign-in's first step (the account alone) is remembered for its second.
const USERNAME_KEPT: Duration = Duration::from_secs(300);

/// Whether new views offer to save and fill passwords: the user's setting.
static ENABLED: AtomicBool = AtomicBool::new(true);

pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
}

pub struct Ivars {
    tab: u64,
    tx: async_channel::Sender<super::Msg>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements; the ivars are dropped with the object.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "TrekBrowserPasswordHandler"]
    #[ivars = Ivars]
    struct Handler;

    unsafe impl NSObjectProtocol for Handler {}

    unsafe impl WKScriptMessageHandlerWithReply for Handler {
        #[unsafe(method(userContentController:didReceiveScriptMessage:replyHandler:))]
        fn received(
            &self,
            _controller: &WKUserContentController,
            message: &WKScriptMessage,
            done: &Block<dyn Fn(*mut AnyObject, *mut NSString)>,
        ) {
            // Nothing goes back to the page.
            done.call((std::ptr::null_mut(), std::ptr::null_mut()));
            let frame = unsafe { message.frameInfo() };
            if !unsafe { frame.isMainFrame() } {
                return;
            }
            let body = unsafe { message.body() }
                .downcast::<NSString>()
                .map(|s| s.to_string())
                .unwrap_or_default();
            if body.len() > 64 * 1024 {
                return;
            }
            let origin = unsafe { frame.securityOrigin() };
            let port = u16::try_from(unsafe { origin.port() }).unwrap_or(0);
            let origin = trek_passkeys::Origin::new(
                &unsafe { origin.protocol() }.to_string(),
                &unsafe { origin.host() }.to_string(),
                port,
            );
            let v = self.ivars();
            let _ = v.tx.try_send(super::Msg::Password {
                tab: v.tab,
                origin: origin.serialize(),
                body: Zeroizing::new(body),
            });
        }
    }
);

/// Give view `wv` (tab `tab`) Trek's saved passwords, before it loads its first page.
pub fn install(wv: &wry::WebView, tab: u64, tx: async_channel::Sender<super::Msg>) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    // Off: Trek keeps and offers nothing, and the script reads nothing the user sends. It is there
    // all the same, for what an agent asks Trek to fill, and to say what Trek filled.
    let keep = format!(
        "globalThis.__trekKeep = {};",
        ENABLED.load(Ordering::Relaxed)
    );
    let controller = unsafe { wv.webview().configuration().userContentController() };
    let handler: Retained<Handler> = {
        let this = mtm.alloc::<Handler>().set_ivars(Ivars { tab, tx });
        unsafe { msg_send![super(this), init] }
    };
    unsafe {
        let world = WKContentWorld::worldWithName(&NSString::from_str(WORLD), mtm);
        let name = NSString::from_str(HANDLER);
        controller.removeScriptMessageHandlerForName_contentWorld(&name, &world);
        controller.addScriptMessageHandlerWithReply_contentWorld_name(
            ProtocolObject::from_ref(&*handler),
            &world,
            &name,
        );
        // In every frame: a sign-in box is often a frame from another site, and an agent's fill
        // goes into that frame (`fill_ref`). In a frame the script only waits to be called: it
        // reads nothing and says nothing (and this handler takes the top frame's word alone).
        for source in [keep.as_str(), JS] {
            controller.addUserScript(
                &WKUserScript::initWithSource_injectionTime_forMainFrameOnly_inContentWorld(
                    WKUserScript::alloc(mtm),
                    &NSString::from_str(source),
                    WKUserScriptInjectionTime::AtDocumentStart,
                    false,
                    &world,
                ),
            );
        }
    }
}

/// Fill `username` and `password` into the page `wv` shows, in Trek's world, if it is still at
/// `origin`. The script's answer: `filled`, `username` (a first step: the account only),
/// `moved` (the page went elsewhere) or `none` (no field to fill).
fn fill(
    wv: &wry::WebView,
    origin: &str,
    username: &str,
    password: &str,
) -> async_channel::Receiver<String> {
    // The values go as the call's arguments, never into the script's text.
    in_world(
        wv,
        "return globalThis.__trekFill ? globalThis.__trekFill(o, u, p) : 'none';",
        &[("o", origin), ("u", username), ("p", password)],
    )
}

/// Fill the field `r` names for an agent with `value` (and where else the form may be sent, as the
/// user was told), or (with none) ask whether Trek could: the script's answer (`passwords.js`,
/// `__trekFillRef`). `frame`: the frame from another site the field is in, where the script then
/// runs, held to that frame's own `origin` and `document`.
fn fill_ref(
    wv: &wry::WebView,
    frame: Option<&super::frames::Frame>,
    origin: &str,
    r: &str,
    field: &str,
    value: Option<(&str, &str)>,
    document: &str,
) -> async_channel::Receiver<String> {
    let (value, sends) = value.unzip();
    let script = "return globalThis.__trekFillRef ? globalThis.__trekFillRef(o, r, k, go === 'yes' ? v : null, s, d, f) : 'none';";
    let args = [
        ("s", sends.unwrap_or_default()),
        ("d", document),
        ("o", origin),
        ("r", r),
        ("k", field),
        ("go", if value.is_some() { "yes" } else { "no" }),
        ("v", value.unwrap_or_default()),
        ("f", if frame.is_some() { "yes" } else { "no" }),
    ];
    match (frame, MainThreadMarker::new()) {
        (None, _) => in_world(wv, script, &args),
        (Some(frame), Some(mtm)) => {
            // SAFETY: on the main thread, which `mtm` says this is.
            let world = unsafe { WKContentWorld::worldWithName(&NSString::from_str(WORLD), mtm) };
            super::frames::in_passwords_world(wv, frame, &world, script, &args)
        }
        (Some(_), None) => {
            let (tx, rx) = async_channel::bounded(1);
            let _ = tx.try_send(String::new());
            rx
        }
    }
}

/// Where an agent's fill goes: the front tab's page (its tab, origin and document), and the frame
/// from another site in it that holds the field, if one does, with the document that frame had
/// when Trek asked whether it could fill there.
pub(super) struct FillAt {
    pub page: (u64, String, u64),
    pub frame: Option<super::frames::Frame>,
    pub born: String,
}

impl FillAt {
    /// The origin the value goes to: the frame's, or the page's.
    pub fn origin(&self) -> &str {
        self.frame
            .as_ref()
            .map_or(self.page.1.as_str(), |f| f.origin.as_str())
    }
}

/// Tell tab `wv`'s page script that an agent ran a script in this document. Its answer is `filled`
/// when the document holds something Trek filled in.
fn mark_scripted(wv: &wry::WebView) -> async_channel::Receiver<String> {
    in_world(
        wv,
        "return globalThis.__trekScripted ? globalThis.__trekScripted() : 'none';",
        &[],
    )
}

/// Whether the document `wv` shows holds something Trek filled in (`filled`), by its own account: a
/// page the back/forward cache brings back says so before the panel has heard.
fn holds(wv: &wry::WebView) -> async_channel::Receiver<String> {
    in_world(
        wv,
        "return globalThis.__trekHolds ? globalThis.__trekHolds() : 'none';",
        &[],
    )
}

/// Run `script` (with `args` as its named arguments) in Trek's passwords world, top frame;
/// its answer as text ("" when there was none).
fn in_world(
    wv: &wry::WebView,
    script: &str,
    args: &[(&str, &str)],
) -> async_channel::Receiver<String> {
    let (tx, rx) = async_channel::bounded(1);
    let Some(mtm) = MainThreadMarker::new() else {
        let _ = tx.try_send(String::new());
        return rx;
    };
    let done = RcBlock::new(move |value: *mut AnyObject, _error: *mut NSError| {
        let answer = unsafe { value.as_ref() }
            .and_then(|v| v.downcast_ref::<NSString>())
            .map(|s| s.to_string())
            .unwrap_or_default();
        let _ = tx.try_send(answer);
    });
    let keys: Vec<Retained<NSString>> = args.iter().map(|(k, _)| NSString::from_str(k)).collect();
    let values: Vec<Retained<NSString>> = args.iter().map(|(_, v)| NSString::from_str(v)).collect();
    let key_refs: Vec<&NSString> = keys.iter().map(|k| &**k).collect();
    let value_refs: Vec<&AnyObject> = values.iter().map(|v| -> &AnyObject { v }).collect();
    let args = NSDictionary::<NSString, AnyObject>::from_slices(&key_refs, &value_refs);
    unsafe {
        let world = WKContentWorld::worldWithName(&NSString::from_str(WORLD), mtm);
        wv.webview()
            .callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
                &NSString::from_str(script),
                Some(&args),
                None,
                &world,
                Some(&done),
            );
    }
    rx
}

/// What a tab's page said about its fields, and what Trek could fill there.
#[derive(Default)]
pub(super) struct TabPasswords {
    /// The page's origin, as WebKit gave it with the last message.
    origin: String,
    password_field: bool,
    username_field: bool,
    /// The passwords Trek keeps that this page may take.
    pub(super) offers: Vec<(Entry, Fill)>,
    /// A sign-in's first step: the account, its origin, and when.
    username: Option<(String, String, Instant)>,
    /// Trek filled a password into this page (until it navigates): an agent's script there
    /// asks the user every time.
    pub(super) filled: bool,
    /// What Trek filled is a purchase the user approved (`payments`): placing that order doesn't
    /// ask again, if it's the next thing the agent does here.
    pub(super) paid: bool,
    /// The user names Trek filled for an agent: kept out of its answers while this page is here.
    /// (Not for longer, as passwords are: a user name is in half of a site's addresses.)
    names: Vec<Zeroizing<String>>,
    /// An agent ran a script in this page: it could have left a listener for what Trek fills
    /// in, so Trek fills only after a reload.
    scripted: bool,
    /// When the page's document began (its own clock, in Trek's world; ms since 1970).
    born: u64,
    /// The fields Trek filled for an agent: each one's ref, and the reference it came from.
    agent_fields: Vec<(String, String)>,
    /// Pages in other tabs an agent ran a script in while this page was there, whose records
    /// went since (`MAX_SCRIPTS`): the tab and origin of each ("": any site). A frame of that
    /// site in this page is one such a script could have reached (`scripted_beside_frame`).
    beside: Vec<(u64, String)>,
    /// The origins of the frames from other sites in this page that Trek filled a sign-in into:
    /// a page of such a frame's site in another tab can reach into the frame, as it could into
    /// a page of its own site (`filled_within_reach`).
    filled_frames: Vec<String>,
}

/// A page an agent ran a script in.
struct Script {
    tab: u64,
    /// The page's origin ("" when Trek didn't know it: it counts for every site).
    origin: String,
    /// When that page went (ms since 1970); `None` while it's open.
    until: Option<u64>,
}

impl Script {
    /// Whether it was in another tab while tab `tab`'s page `t` was there.
    fn beside(&self, tab: u64, t: &TabPasswords) -> bool {
        self.tab != tab && self.until.is_none_or(|u| t.born <= u)
    }

    /// Whether it could have left something in tab `tab`'s page `t`: a page of the same site that
    /// was there while this one was.
    fn reached(&self, tab: u64, t: &TabPasswords) -> bool {
        self.beside(tab, t) && (self.origin.is_empty() || same_site(&self.origin, &t.origin))
    }
}

/// The most origins a page keeps of scripts that ran beside it and were forgotten since: past
/// that, one counts for every site.
const MAX_BESIDE: usize = 32;

/// A script ran in a window of `group`: a window that opened another can reach into it whatever
/// either loads since, if they're of the same site by then. So what it left may be in any of them.
struct Taint {
    group: u64,
    /// The origin it ran at ("": unknown, so any).
    origin: String,
}

/// The sites an agent ran a script at since Trek opened, by origin.
static SCRIPT_SITES: std::sync::Mutex<std::collections::BTreeSet<String>> =
    std::sync::Mutex::new(std::collections::BTreeSet::new());

/// Whether an agent ran a script at `origin`, or another of its site, since Trek opened: it could
/// have left something in what the site keeps in the browser, which a reload doesn't clear.
fn script_ran_at(origin: &str) -> bool {
    SCRIPT_SITES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .any(|o| same_site(o, origin))
}

fn same_site(a: &str, b: &str) -> bool {
    a == b || trek_passkeys::vault::fills(a, b).is_some()
}

/// The most pages with a script Trek remembers after they went.
const MAX_SCRIPTS: usize = 400;

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// The bar's question.
pub(super) enum BarAsk {
    /// Which account to fill (`offers`, as the tab had them when the key was pressed).
    Fill {
        tab: u64,
        origin: String,
        offers: Vec<(Entry, Fill)>,
    },
    /// Save the password the user just sent (`update`: Trek keeps another for that account).
    Save {
        tab: u64,
        origin: String,
        username: String,
        password: Zeroizing<String>,
        update: bool,
    },
    /// The user said yes: Touch ID is up (filling), or the save is under way.
    Busy { tab: u64, origin: String },
    /// An agent ran a script in the page: fill after a reload. `windows`: or in one that it opened,
    /// or that opened it, still open; those have to close first.
    Reload {
        tab: u64,
        origin: String,
        windows: bool,
    },
}

impl BarAsk {
    fn tab(&self) -> u64 {
        match self {
            BarAsk::Fill { tab, .. }
            | BarAsk::Save { tab, .. }
            | BarAsk::Busy { tab, .. }
            | BarAsk::Reload { tab, .. } => *tab,
        }
    }

    fn origin(&self) -> &str {
        match self {
            BarAsk::Fill { origin, .. }
            | BarAsk::Save { origin, .. }
            | BarAsk::Busy { origin, .. }
            | BarAsk::Reload { origin, .. } => origin,
        }
    }
}

/// What Trek filled, by tab (a tab's number is never used again in a run).
type Filled = std::sync::Arc<std::sync::Mutex<HashMap<u64, Vec<Zeroizing<String>>>>>;

/// The panel's saved-password state.
#[derive(Default)]
pub(super) struct State {
    pub(super) tabs: HashMap<u64, TabPasswords>,
    bar: Option<(BarAsk, Instant)>,
    /// The passwords Trek filled into each tab, kept until Trek quits: no agent tool's answer
    /// carries one (`password_redact`), whatever page, or tab, shows it by then.
    filled_secrets: Filled,
    /// The pages agents ran scripts in.
    scripts: Vec<Script>,
    /// The windows that can reach each other: each open tab a page opened, and the one it did it
    /// from, by the number of the first of them.
    groups: HashMap<u64, u64>,
    /// When a window of each group last closed (ms since 1970).
    closed: HashMap<u64, u64>,
    taints: Vec<Taint>,
}

impl State {
    /// A Browser's own, with what was filled in the ones before it: closing the Browser and
    /// opening it again doesn't make a password the agent's.
    pub(super) fn of_this_run() -> Self {
        static FILLED: std::sync::LazyLock<Filled> = std::sync::LazyLock::new(Filled::default);
        Self {
            filled_secrets: FILLED.clone(),
            ..Self::default()
        }
    }

    fn filled(&self) -> std::sync::MutexGuard<'_, HashMap<u64, Vec<Zeroizing<String>>>> {
        self.filled_secrets
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    /// An agent's script ran in tab `tab`'s page.
    fn script_ran(&mut self, tab: u64) {
        let entry = self.tabs.entry(tab).or_default();
        entry.scripted = true;
        let origin = entry.origin.clone();
        if !origin.is_empty() {
            SCRIPT_SITES
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(origin.clone());
        }
        let group = self.group(tab);
        if !self
            .taints
            .iter()
            .any(|t| t.group == group && t.origin == origin)
        {
            self.taints.push(Taint {
                group,
                origin: origin.clone(),
            });
        }
        match self
            .scripts
            .iter_mut()
            .find(|s| s.tab == tab && s.until.is_none())
        {
            Some(s) => s.origin = origin,
            None => self.scripts.push(Script {
                tab,
                origin,
                until: None,
            }),
        }
        if self.scripts.len() > MAX_SCRIPTS
            && let Some(i) = self.scripts.iter().position(|s| s.until.is_some())
        {
            // The pages it could have reached that are still open keep what it meant for them:
            // the page itself, and a frame of the script's site in it.
            let gone = self.scripts.remove(i);
            for (tab, t) in &mut self.tabs {
                t.scripted |= gone.reached(*tab, t);
                if !gone.beside(*tab, t) || t.beside.iter().any(|(_, o)| *o == gone.origin) {
                    continue;
                }
                if t.beside.len() >= MAX_BESIDE {
                    t.beside.clear();
                    t.beside.push((gone.tab, String::new()));
                } else {
                    t.beside.push((gone.tab, gone.origin.clone()));
                }
            }
        }
    }

    fn group(&self, tab: u64) -> u64 {
        self.groups.get(&tab).copied().unwrap_or(tab)
    }

    /// A page in tab `opener` opened tab `tab`.
    fn opened(&mut self, opener: u64, tab: u64) {
        let group = self.group(opener);
        self.groups.insert(opener, group);
        self.groups.insert(tab, group);
    }

    /// Tab `tab` closed.
    fn tab_closed(&mut self, tab: u64, now: u64) {
        let group = self.group(tab);
        self.groups.remove(&tab);
        if self.groups.values().any(|g| *g == group) {
            self.closed.insert(group, now);
        } else {
            self.closed.remove(&group);
            self.taints.retain(|t| t.group != group);
        }
    }

    /// Whether the other windows of tab `tab`'s group have to close before Trek fills it.
    fn shares_a_script(&self, tab: u64) -> bool {
        !self.windows_beside(tab).is_empty()
            && self.tabs.get(&tab).is_some_and(|t| self.tainted(tab, t))
    }

    /// The other open windows of tab `tab`'s group.
    fn windows_beside(&self, tab: u64) -> Vec<u64> {
        let group = self.group(tab);
        let mut out: Vec<u64> = self
            .groups
            .iter()
            .filter(|(t, g)| **g == group && **t != tab)
            .map(|(t, _)| *t)
            .collect();
        out.sort_unstable();
        out
    }

    /// Whether a script that ran in one of tab `tab`'s group could be in its page now.
    fn tainted(&self, tab: u64, t: &TabPasswords) -> bool {
        let group = self.group(tab);
        self.taints
            .iter()
            .any(|s| s.group == group && (s.origin.is_empty() || same_site(&s.origin, &t.origin)))
            && (!self.windows_beside(tab).is_empty()
                || self.closed.get(&group).is_some_and(|at| t.born <= *at))
    }

    /// Tab `tab`'s page said its first word. Alone in its group, with no script in it and begun
    /// after the last of the others closed, it starts the group afresh.
    fn page_began(&mut self, tab: u64) {
        let group = self.group(tab);
        if self.windows_beside(tab).is_empty() && !self.reached_by_script(tab) {
            self.taints.retain(|t| t.group != group);
        }
    }

    /// Tab `tab`'s page is going.
    fn page_went(&mut self, tab: u64, now: u64) {
        self.tabs.remove(&tab);
        for s in &mut self.scripts {
            if s.tab == tab && s.until.is_none() {
                s.until = Some(now);
            }
        }
    }

    /// Whether a script an agent ran could be in tab `tab`'s page: one that ran in it, or in a
    /// page of the same site in another tab while this one was there. Two windows of a site that
    /// one of them opened can reach into each other, so either could hold a listener.
    fn reached_by_script(&self, tab: u64) -> bool {
        let Some(t) = self.tabs.get(&tab) else {
            return false;
        };
        t.scripted || self.tainted(tab, t) || self.scripts.iter().any(|s| s.reached(tab, t))
    }

    /// The other tabs where an agent ran a script at the site of `origin` while tab `tab`'s page
    /// was there: what `reached_by_script` says of a page, for a frame of that site in it. A
    /// sign-in box framed by a shop is the same sign-in site a script next door could reach.
    fn scripted_beside_frame(&self, tab: u64, origin: &str) -> Vec<u64> {
        let Some(t) = self.tabs.get(&tab) else {
            return vec![];
        };
        let reaches = |o: &str| o.is_empty() || same_site(o, origin);
        let live = self.scripts.iter().filter(|s| s.beside(tab, t));
        let mut out: Vec<u64> = live
            .map(|s| (s.tab, s.origin.as_str()))
            // And those whose records went while this page stayed.
            .chain(t.beside.iter().map(|(tab, o)| (*tab, o.as_str())))
            .filter(|(_, o)| reaches(o))
            .map(|(tab, _)| tab)
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// The other tabs whose open page could reach into tab `tab`'s.
    fn scripted_beside(&self, tab: u64) -> Vec<u64> {
        let Some(t) = self.tabs.get(&tab) else {
            return vec![];
        };
        let mut out: Vec<u64> = self
            .scripts
            .iter()
            .filter(|s| {
                s.tab != tab
                    && s.until.is_none()
                    && (s.origin.is_empty() || same_site(&s.origin, &t.origin))
            })
            .map(|s| s.tab)
            .collect();
        out.dedup();
        out
    }

    /// Whether a tab other than `tab`, whose page is at `origin` (empty: one that has none of its
    /// own, such as a blank popup with its opener's), holds something Trek filled and is of the
    /// same site: the page itself, or a frame in it that Trek filled (a sign-in box from
    /// `origin`'s site framed by a shop is as much within that site's reach as its own page).
    fn filled_within_reach(&self, tab: u64, origin: &str) -> bool {
        self.tabs.iter().any(|(id, t)| {
            *id != tab
                && t.filled
                && (origin.is_empty()
                    || t.origin.is_empty()
                    || same_site(&t.origin, origin)
                    || t.filled_frames.iter().any(|f| same_site(f, origin)))
        })
    }

    /// Trek filled a sign-in into a frame at `origin` in tab `tab`'s page.
    fn filled_in_frame(&mut self, tab: u64, origin: &str) {
        if let Some(t) = self.tabs.get_mut(&tab)
            && !t.filled_frames.iter().any(|f| f == origin)
        {
            t.filled = true;
            t.filled_frames.push(origin.to_string());
        }
    }

    /// Keep `value` to take it out of every agent tool's answer (`password_redact`).
    fn keep_out(&mut self, tab: u64, value: Zeroizing<String>) {
        let mut all = self.filled();
        let kept = all.entry(tab).or_default();
        if !kept.iter().any(|k| k.as_str() == value.as_str()) {
            kept.push(value);
        }
    }
}

/// A site as the bar names it: the origin without `https://`.
fn shown(origin: &str) -> &str {
    origin.strip_prefix("https://").unwrap_or(origin)
}

/// An account's name as the bar shows it: the site wrote it (or an import, in earlier versions), so it is one short
/// line with nothing invisible in it (`trek_passkeys::store::named`).
fn account(name: &str) -> String {
    trek_passkeys::store::named(name, "").unwrap_or_else(|| "no user name".into())
}

/// What the bar says: headline, note, its no and its yes buttons.
pub(super) struct BarWords {
    pub headline: String,
    pub note: String,
    pub no: Option<&'static str>,
    pub yes: Vec<String>,
}

fn words(ask: &BarAsk) -> BarWords {
    let here = crate::words::words().this_computer;
    match ask {
        BarAsk::Fill { origin, offers, .. } => BarWords {
            headline: if offers.len() == 1 {
                format!("On {}: fill “{}”?", shown(origin), account(&offers[0].0.username))
            } else {
                format!("On {}: fill which password?", shown(origin))
            },
            note: "Touch ID or your password confirms it. Trek fills this page itself, never a frame inside it.".into(),
            no: Some("Not Now"),
            yes: if offers.len() == 1 {
                vec!["Fill".into()]
            } else {
                offers
                    .iter()
                    .map(|(e, f)| match f {
                        Fill::Exact => account(&e.username),
                        Fill::SameSite => format!("{} ({})", account(&e.username), e.site()),
                    })
                    .collect()
            },
        },
        BarAsk::Save {
            origin,
            username,
            update,
            ..
        } => BarWords {
            headline: if *update {
                format!("On {}: update “{}”?", shown(origin), account(username))
            } else {
                format!("On {}: save “{}”?", shown(origin), account(username))
            },
            note: format!(
                "Trek keeps it on {here}, sealed under a key in your login keychain, and offers it only on this site. Settings › Passwords & Keys has everything it keeps."
            ),
            no: Some("Not Now"),
            yes: vec![if *update { "Update" } else { "Save" }.into()],
        },
        BarAsk::Reload {
            origin,
            windows: true,
            ..
        } => BarWords {
            headline: format!("On {}: close its other windows first", shown(origin)),
            note: "An agent ran a script in this page or in a window it shares with another tab, and that could read a password Trek fills in. Close the other window, reload this page, and the key fills it.".into(),
            no: Some("OK"),
            yes: vec![],
        },
        BarAsk::Reload { origin, .. } => BarWords {
            headline: format!("On {}: reload the page, then fill", shown(origin)),
            note: "An agent ran a script on this page or another tab of this site, and it could read a password Trek fills in. Reloading starts them afresh; the key fills it then.".into(),
            no: Some("Not Now"),
            yes: vec!["Reload".into()],
        },
        BarAsk::Busy { origin, .. } => BarWords {
            headline: format!("On {}: confirm it’s you", shown(origin)),
            note: "Touch ID or your Mac’s password, in the system’s own prompt.".into(),
            no: None,
            yes: vec![],
        },
    }
}

impl BrowserPanel {
    /// A message from tab `tab`'s page (its top frame, at `origin` by WebKit's account).
    pub(super) fn password_message(
        &mut self,
        tab: u64,
        origin: String,
        body: Zeroizing<String>,
        cx: &mut Context<Self>,
    ) {
        let Ok(msg) = serde_json::from_str::<Value>(&body) else {
            return;
        };
        let text = |k: &str| msg[k].as_str().unwrap_or_default().to_string();
        match msg["kind"].as_str() {
            Some("fields") => {
                let entry = self.passwords.tabs.entry(tab).or_default();
                if entry.origin != origin {
                    // An agent's script marked before the page's first word still counts, and
                    // so does one that ran beside it by then.
                    let early = entry.origin.is_empty();
                    let scripted = entry.scripted && early;
                    let beside = match early {
                        true => std::mem::take(&mut entry.beside),
                        false => vec![],
                    };
                    *entry = TabPasswords {
                        origin: origin.clone(),
                        scripted,
                        beside,
                        ..TabPasswords::default()
                    };
                }
                entry.password_field = msg["password"].as_bool() == Some(true);
                entry.username_field = msg["username"].as_bool() == Some(true);
                // What the page's script world remembers of this document (one the back/forward
                // cache brought back has both still).
                entry.filled |= msg["filled"].as_bool() == Some(true);
                entry.born = msg["born"].as_u64().unwrap_or(0);
                if entry.scripted || msg["scripted"].as_bool() == Some(true) {
                    self.passwords.script_ran(tab);
                }
                self.passwords.page_began(tab);
                self.password_offers_refresh(tab, cx);
            }
            // Off since the page opened: nothing of what the user sends is kept.
            _ if !ENABLED.load(Ordering::Relaxed) => {}
            Some("username") => {
                let name = trek_passkeys::text::one_line(&text("username"));
                if let Some(t) = self.passwords.tabs.get_mut(&tab)
                    && !name.is_empty()
                {
                    t.username = Some((origin, name, Instant::now()));
                }
            }
            Some("submitted") => {
                if self.passkey_agent(cx).is_some() || self.agent.acting() {
                    return;
                }
                let password = Zeroizing::new(text("password"));
                if password.is_empty() || password.len() > trek_passkeys::text::MAX_VALUE {
                    return;
                }
                // The page wrote it: one line, nothing invisible in it.
                let mut username = trek_passkeys::text::one_line(&text("username"));
                if username.is_empty()
                    && let Some((o, name, at)) = self
                        .passwords
                        .tabs
                        .get(&tab)
                        .and_then(|t| t.username.clone())
                    && o == origin
                    && at.elapsed() < USERNAME_KEPT
                {
                    username = name;
                }
                if trek_passkeys::text::web_origin(&origin).as_deref() != Some(origin.as_str()) {
                    return;
                }
                let (o, u, p) = (origin.clone(), username.clone(), password.clone());
                cx.spawn(async move |this, cx| {
                    let saved = cx
                        .background_spawn(async move { Vault::default().same_as_saved(&o, &u, &p) })
                        .await;
                    let update = match saved {
                        Ok(None) => false,
                        Ok(Some(false)) => true,
                        // The same password, or a list that can't be read: nothing to offer.
                        Ok(Some(true)) | Err(_) => return,
                    };
                    let _ = this.update(cx, |p, cx| {
                        p.passwords.bar = Some((
                            BarAsk::Save {
                                tab,
                                origin,
                                username,
                                password,
                                update,
                            },
                            Instant::now(),
                        ));
                        cx.notify();
                    });
                })
                .detach();
            }
            _ => {}
        }
    }

    /// Read again what tab `tab`'s page may be offered, off the main thread.
    fn password_offers_refresh(&mut self, tab: u64, cx: &mut Context<Self>) {
        let Some(t) = self.passwords.tabs.get(&tab) else {
            return;
        };
        if !t.password_field && !t.username_field || !ENABLED.load(Ordering::Relaxed) {
            if let Some(t) = self.passwords.tabs.get_mut(&tab) {
                t.offers.clear();
            }
            cx.notify();
            return;
        }
        let origin = t.origin.clone();
        cx.spawn(async move |this, cx| {
            let o = origin.clone();
            let offers = cx
                .background_spawn(async move { Vault::default().for_page(&o).unwrap_or_default() })
                .await;
            let _ = this.update(cx, |p, cx| {
                if let Some(t) = p.passwords.tabs.get_mut(&tab)
                    && t.origin == origin
                {
                    t.offers = offers;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Tab `tab`'s page is going: what Trek knew of it goes, and an offer to fill it. An offer
    /// to save what the user just sent stays (a sign-in moves on to the next page), unless the
    /// tab itself `closed`.
    pub(super) fn passwords_gone(&mut self, tab: u64, closed: bool, cx: &mut Context<Self>) {
        self.passwords.page_went(tab, now_ms());
        if closed {
            self.passwords.tab_closed(tab, now_ms());
        }
        if self
            .passwords
            .bar
            .as_ref()
            .is_some_and(|(a, _)| a.tab() == tab && (closed || matches!(a, BarAsk::Fill { .. })))
        {
            self.passwords.bar = None;
        }
        cx.notify();
    }

    /// A page in tab `opener` opened tab `tab`: each can reach into the other.
    pub(super) fn password_popup(&mut self, opener: u64, tab: u64) {
        self.passwords.opened(opener, tab);
    }

    /// Whether a password Trek filled is in tab `tab`'s page.
    pub(super) fn password_filled(&self, tab: u64) -> bool {
        self.passwords.tabs.get(&tab).is_some_and(|t| t.filled)
    }

    /// Whether another tab holds a password Trek filled that a script in tab `tab`'s page could
    /// reach: two windows of a site that one of them opened can read each other.
    pub(super) fn password_filled_beside(&self, tab: u64) -> bool {
        let here = self
            .passwords
            .tabs
            .get(&tab)
            .map(|t| t.origin.clone())
            .filter(|o| !o.is_empty())
            .or_else(|| {
                let t = self.tabs.iter().find(|t| t.id == tab)?;
                trek_passkeys::text::web_origin(&t.page.url)
            })
            .unwrap_or_default();
        self.passwords.filled_within_reach(tab, &here)
    }

    /// Whether `url` has a password Trek filled in it, or tab `tab` has had one: its address and
    /// its history aren't kept on disk then.
    pub(super) fn password_in_address(&self, url: &str) -> bool {
        // As a form (`+` for a space) or a script writes it, whatever it left alone.
        let read = |url: &str| crate::note_images::percent_decode(url);
        let (plain, form) = (read(url), read(&url.replace('+', " ")));
        self.passwords
            .filled()
            .values()
            .flatten()
            .filter(|s| !trek_core::secrets::too_short_to_scrub(s))
            .any(|s| {
                plain.contains(s.as_str())
                    || form.contains(s.as_str())
                    || trek_core::secrets::encodings(s)
                        .iter()
                        .any(|form| url.contains(form.as_str()))
            })
    }

    pub(super) fn password_was_filled_in(&self, tab: u64) -> bool {
        self.passwords.filled().contains_key(&tab)
    }

    /// An agent is about to run a script in tab `tab`'s page: Trek won't fill that page until
    /// it reloads (the script could leave a listener for the password, or point the form
    /// elsewhere).
    /// What its page says to that: `filled` when it holds something Trek filled in.
    pub(super) fn password_agent_script(
        &mut self,
        tab: u64,
        cx: &mut Context<Self>,
    ) -> Option<async_channel::Receiver<String>> {
        self.passwords.script_ran(tab);
        let t = self.tabs.iter().find(|t| t.id == tab)?;
        Some(mark_scripted(t.view.read(cx).raw()))
    }

    /// Ask tab `tab`'s page whether it holds something Trek filled in (`holds`).
    pub(super) fn password_held(
        &self,
        tab: u64,
        cx: &mut Context<Self>,
    ) -> Option<async_channel::Receiver<String>> {
        let t = self.tabs.iter().find(|t| t.id == tab)?;
        Some(holds(t.view.read(cx).raw()))
    }

    /// What tab `tab` needs before Trek fills it, said to an agent, when a script could be in it.
    pub(super) fn password_script_refusal(&self, tab: u64, what: &str) -> Option<String> {
        if !self.passwords.reached_by_script(tab) {
            return None;
        }
        // The windows one of which opened the others first: those have to close.
        if self.passwords.shares_a_script(tab) {
            let windows = self.passwords.windows_beside(tab);
            return Some(format!(
                "An agent ran a script in this page or a window it shares with another (tab {}), and each can reach into the other, so Trek won't fill {what} here yet. Close the other, then reload this one (browser_reload) and ask again.",
                windows
                    .iter()
                    .map(u64::to_string)
                    .collect::<Vec<_>>()
                    .join(", tab ")
            ));
        }
        let beside = self.passwords.scripted_beside(tab);
        Some(if beside.is_empty() {
            format!(
                "An agent ran a script in this page, so Trek won't fill {what} into it until it reloads. Reload it (browser_reload), then ask again."
            )
        } else {
            format!(
                "An agent ran a script in another tab of this site (tab {}), which could reach into this one, so Trek won't fill {what} here yet. Close that tab or reload it, then reload this one (browser_reload) and ask again.",
                beside
                    .iter()
                    .map(u64::to_string)
                    .collect::<Vec<_>>()
                    .join(", tab ")
            )
        })
    }

    /// The front tab, its page's origin (WebKit's word) and which document it is, for an agent's
    /// fill.
    pub(super) fn agent_fill_page(&self) -> Result<(u64, String, u64), String> {
        let tab = self.active;
        let origin = self
            .passwords
            .tabs
            .get(&tab)
            .map(|t| t.origin.clone())
            .filter(|o| trek_passkeys::text::web_origin(o).as_deref() == Some(o.as_str()))
            .ok_or("This page isn't a site Trek can fill a sign-in on (or it's still loading).")?;
        Ok((tab, origin, self.document_of(tab).unwrap_or_default()))
    }

    /// Whether an agent ran a script at `origin`'s site since Trek opened.
    pub(super) fn script_ran_at(&self, origin: &str) -> bool {
        script_ran_at(origin)
    }

    /// Whether Trek could fill field `r` of `page` (tab, origin and document) (`value` none), or
    /// fill it with `value`, its form sent nowhere else than the user was told. The page is checked
    /// again each time, and once more by the script in it.
    pub(super) fn agent_fill(
        &mut self,
        into: &FillAt,
        r: &str,
        field: &str,
        value: Option<(&Zeroizing<String>, &str)>,
        cx: &mut Context<Self>,
    ) -> Result<async_channel::Receiver<String>, String> {
        let page = &into.page;
        let (tab, origin) = (page.0, page.1.as_str());
        if let Some(why) = self.password_script_refusal(tab, "a sign-in") {
            return Err(why);
        }
        if self.active != tab || self.agent_fill_page()? != *page {
            return Err(format!(
                "The page in front isn't the one at {origin} any more, so nothing was filled."
            ));
        }
        // A frame from another site: a script an agent ran at that site in another tab counts
        // against it as it would against a page of that site.
        if let Some(frame) = &into.frame {
            let beside = self.passwords.scripted_beside_frame(tab, &frame.origin);
            if !beside.is_empty() {
                return Err(format!(
                    "An agent ran a script in another tab at the frame's site (tab {}), which could reach into this frame, so Trek won't fill a sign-in there yet. Close that tab, then reload this page (browser_reload) and ask again.",
                    beside
                        .iter()
                        .map(u64::to_string)
                        .collect::<Vec<_>>()
                        .join(", tab ")
                ));
            }
        }
        let Some(t) = self.tabs.iter().find(|t| t.id == tab) else {
            return Err("The tab was closed, so nothing was filled.".into());
        };
        if let Some((value, _)) = value {
            // Before it goes in: whatever the page does with it, no answer carries it.
            if field != "username" {
                self.passwords.keep_out(tab, value.clone());
            }
            if let Some(t) = self.passwords.tabs.get_mut(&tab) {
                t.filled = true;
                if field == "username" {
                    t.names.push(value.clone());
                }
            }
        }
        // In a frame: the frame's own origin, and the document it had when the user was asked.
        let document = match &into.frame {
            Some(_) => into.born.clone(),
            None => page.2.to_string(),
        };
        Ok(fill_ref(
            t.view.read(cx).raw(),
            into.frame.as_ref(),
            into.origin(),
            r,
            field,
            value.map(|(v, sends)| (v.as_str(), sends)),
            &document,
        ))
    }

    /// Trek filled a field in a frame at `origin` of tab `tab`'s page. The frame's site is kept:
    /// a script in another tab at that site could reach into the frame. And the page's own
    /// script world is told too, as after a purchase, since it's the page that says it holds a
    /// fill when the panel has forgotten (the back/forward cache brought it back, a load began
    /// and never came).
    pub(super) fn agent_filled_in_frame(&mut self, tab: u64, origin: &str, cx: &mut Context<Self>) {
        self.passwords.filled_in_frame(tab, origin);
        if let Some(t) = self.tabs.iter().find(|t| t.id == tab) {
            let _ = in_world(
                t.view.read(cx).raw(),
                "return globalThis.__trekMarkFilled ? globalThis.__trekMarkFilled() : 'none';",
                &[],
            );
        }
    }

    /// The page said no before anything went in: `page`'s tab counts as filled only if it already
    /// did (`before`). The value stays out of every answer all the same.
    pub(super) fn agent_fill_refused(&mut self, page: &(u64, String, u64), before: bool) {
        if let Some(t) = self.passwords.tabs.get_mut(&page.0)
            && t.born == page.2
        {
            t.filled = before;
        }
    }

    /// Field `r` of tab `tab` holds what `reference` names, as a snapshot then says.
    pub(super) fn agent_filled(&mut self, tab: u64, r: &str, reference: &str) {
        if let Some(t) = self.passwords.tabs.get_mut(&tab) {
            t.agent_fields.retain(|(had, _)| had != r);
            t.agent_fields.push((r.to_string(), reference.to_string()));
        }
    }

    /// The fields of the front tab's page Trek filled for an agent: each ref and its reference.
    pub(super) fn agent_filled_fields(&self) -> Vec<(String, String)> {
        self.passwords
            .tabs
            .get(&self.active)
            .map(|t| t.agent_fields.clone())
            .unwrap_or_default()
    }

    /// A purchase Trek filled into tab `tab` (`payments`): the page counts as filled, as after a
    /// password, and `values` are taken out of every agent tool's answer from now on.
    /// The page's own script world remembers it too, for a page the back/forward cache brings back.
    pub(super) fn password_payment_filled(
        &mut self,
        tab: u64,
        values: Vec<Zeroizing<String>>,
        cx: &mut Context<Self>,
    ) {
        let t = self.passwords.tabs.entry(tab).or_default();
        t.filled = true;
        for v in values {
            self.passwords.keep_out(tab, v);
        }
        if let Some(t) = self.tabs.iter().find(|t| t.id == tab) {
            let _ = in_world(
                t.view.read(cx).raw(),
                "return globalThis.__trekMarkFilled ? globalThis.__trekMarkFilled() : 'none';",
                &[],
            );
        }
    }

    /// When tab `tab`'s document began: which page it is.
    pub(super) fn document_of(&self, tab: u64) -> Option<u64> {
        self.passwords.tabs.get(&tab).map(|t| t.born)
    }

    /// The card went into the page tab `tab` had then (`document`): placing that order is the
    /// purchase the user approved.
    pub(super) fn purchase_filled(&mut self, tab: u64, document: Option<u64>) {
        if let Some(t) = self.passwords.tabs.get_mut(&tab)
            && Some(t.born) == document
        {
            t.paid = true;
        }
    }

    /// Take every password Trek filled in (in any tab) out of an agent tool's answer, in the forms
    /// a page or an address carries one (percent-encoded, base64, escaped in JSON).
    pub(super) fn password_redact(&self, result: &mut Result<Value, String>) {
        let mut forms: Vec<Zeroizing<String>> = self
            .passwords
            .filled()
            .values()
            .chain(self.passwords.tabs.values().map(|t| &t.names))
            .flatten()
            .filter(|s| s.chars().count() >= 4)
            .flat_map(|s| trek_core::secrets::encodings(s))
            .map(Zeroizing::new)
            .collect();
        if forms.is_empty() {
            return;
        }
        // The longest first: a form inside another would leave the rest of it.
        forms.sort_by_key(|f| std::cmp::Reverse(f.len()));
        let secrets: Vec<&str> = forms.iter().map(|f| f.as_str()).collect();
        match result {
            Ok(v) => redact_value(v, &secrets),
            Err(e) => redact_text(e, &secrets),
        }
    }

    /// The site the toolbar's key offers passwords for, when the front tab has some.
    pub(super) fn password_offer(&self) -> Option<&str> {
        if self.passwords.bar.is_some() {
            return None;
        }
        let t = self.passwords.tabs.get(&self.active)?;
        (!t.offers.is_empty() && (t.password_field || t.username_field)).then(|| shown(&t.origin))
    }

    /// The toolbar's key was pressed (or "Use a saved password" on the passkey bar): the front
    /// tab's accounts open on the bar.
    pub(super) fn password_open_offer(&mut self, tab: u64, cx: &mut Context<Self>) -> bool {
        let Some(t) = self.passwords.tabs.get(&tab) else {
            return false;
        };
        if t.offers.is_empty() {
            return false;
        }
        let ask = if self.passwords.reached_by_script(tab) {
            BarAsk::Reload {
                tab,
                origin: t.origin.clone(),
                windows: self.passwords.shares_a_script(tab),
            }
        } else {
            BarAsk::Fill {
                tab,
                origin: t.origin.clone(),
                offers: t.offers.clone(),
            }
        };
        self.passwords.bar = Some((ask, Instant::now()));
        cx.notify();
        true
    }

    /// Whether tab `tab` has passwords Trek could fill on its page now.
    pub(super) fn password_fillable(&self, tab: u64) -> bool {
        self.passwords
            .tabs
            .get(&tab)
            .is_some_and(|t| !t.offers.is_empty() && t.password_field)
    }

    fn password_unsettled(&self) -> bool {
        self.passwords
            .bar
            .as_ref()
            .is_some_and(|(_, since)| since.elapsed() < BAR_SETTLES)
    }

    pub(super) fn password_no(&mut self, cx: &mut Context<Self>) {
        if self
            .passwords
            .bar
            .as_ref()
            .is_some_and(|(a, _)| !matches!(a, BarAsk::Busy { .. }))
        {
            self.passwords.bar = None;
            cx.notify();
        }
    }

    /// The bar's yes: button `choice` (the account, for a fill with several).
    pub(super) fn password_yes(&mut self, choice: usize, cx: &mut Context<Self>) {
        let Some((ask, _)) = self.passwords.bar.take() else {
            return;
        };
        let (tab, origin) = (ask.tab(), ask.origin().to_string());
        match ask {
            BarAsk::Busy { .. } => {
                self.passwords.bar = Some((ask, Instant::now()));
            }
            BarAsk::Reload { .. } => {
                // Another tab's script goes first: it could reach into this page as it loads.
                let mut tabs = self.passwords.scripted_beside(tab);
                tabs.push(tab);
                for id in tabs {
                    if let Some(t) = self.tabs.iter().find(|t| t.id == id) {
                        let _ = t.view.read(cx).raw().reload();
                    }
                }
                cx.notify();
            }
            BarAsk::Save {
                username, password, ..
            } => {
                let o = origin.clone();
                cx.spawn(async move |this, cx| {
                    let saved = cx
                        .background_spawn(async move {
                            Vault::default().save(&o, &username, &password, trek_passkeys::now())
                        })
                        .await;
                    if matches!(saved, Ok(Saved::Added | Saved::Updated)) {
                        // Settings' list, if it's open, reads again.
                        crate::settings_view::passwords::list_changed();
                    }
                    let _ = this.update(cx, |p, cx| {
                        let message = match saved {
                            Ok(Saved::Added) => "Password saved".to_string(),
                            Ok(Saved::Updated) => "Password updated".to_string(),
                            Ok(Saved::Unchanged) => return,
                            Err(e) => e.to_string(),
                        };
                        p.workspace.update(cx, |_, cx| {
                            cx.emit(crate::workspace::WorkspaceEvent::Toast {
                                message,
                                undo: None,
                            })
                        });
                        p.password_offers_refresh(tab, cx);
                    });
                })
                .detach();
                cx.notify();
            }
            BarAsk::Fill { offers, .. } => {
                let Some((entry, _)) = offers.get(choice).cloned() else {
                    return;
                };
                let Some(auth) = trek_passkeys::platform() else {
                    return;
                };
                self.passwords.bar = Some((
                    BarAsk::Busy {
                        tab,
                        origin: origin.clone(),
                    },
                    Instant::now(),
                ));
                cx.notify();
                let reason = format!(
                    "fill your password for {} on {}",
                    account(&entry.username),
                    shown(&origin)
                );
                let id = entry.id.clone();
                // Touch ID is waited for on a thread of its own.
                let (tx, rx) = async_channel::bounded(1);
                std::thread::spawn(move || {
                    let got = auth
                        .verify(&reason)
                        .map_err(|_| ())
                        .and_then(|()| Vault::default().password(&id).map_err(|_| ()))
                        .ok()
                        .flatten();
                    let _ = tx.send_blocking(got);
                });
                cx.spawn(async move |this, cx| {
                    let password = rx.recv().await.ok().flatten();
                    let answer = this.update(cx, |p, cx| {
                        p.passwords.bar = None;
                        cx.notify();
                        let password = password?;
                        // The page must still be the one the user picked the account for.
                        let tab_now = p.tabs.iter().find(|t| t.id == tab)?;
                        let here = p.passwords.tabs.get(&tab).map(|t| t.origin.clone());
                        if here.as_deref() != Some(origin.as_str()) {
                            return None;
                        }
                        // An agent ran a script in it while Touch ID was up.
                        if p.passwords.reached_by_script(tab) {
                            p.passwords.bar = Some((
                                BarAsk::Reload {
                                    tab,
                                    origin: origin.clone(),
                                    windows: p.passwords.shares_a_script(tab),
                                },
                                Instant::now(),
                            ));
                            return None;
                        }
                        p.passwords.keep_out(tab, password.clone());
                        Some(fill(
                            tab_now.view.read(cx).raw(),
                            &origin,
                            &entry.username,
                            &password,
                        ))
                    });
                    let Ok(Some(rx)) = answer else { return };
                    let said = rx.recv().await.unwrap_or_default();
                    if matches!(said.as_str(), "filled" | "username") {
                        let id = entry.id.clone();
                        let _ = this.update(cx, |p, _| {
                            if let Some(t) = p.passwords.tabs.get_mut(&tab) {
                                t.filled |= said == "filled";
                            }
                        });
                        cx.background_spawn(async move {
                            let _ = Vault::default().used(&id, trek_passkeys::now());
                        })
                        .detach();
                    }
                })
                .detach();
            }
        }
    }

    /// The toolbar's key, when the front tab's page could take a password Trek keeps.
    pub(super) fn password_offer_button(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let site = self.password_offer()?.to_string();
        Some(
            super::tool_button(
                "browser-password-offer",
                Lucide::KeyRound,
                format!("Fill a password Trek keeps for {site}"),
            )
            .selected(true)
            .on_click(cx.listener(|this, _, _, cx| {
                let tab = this.active;
                this.password_open_offer(tab, cx);
            }))
            .into_any_element(),
        )
    }

    /// The bar for the front tab's password question, if it has one (and no passkey question,
    /// which goes first).
    pub(super) fn password_bar(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (ask, _) = self.passwords.bar.as_ref()?;
        if ask.tab() != self.active || self.passkey_front().is_some() {
            return None;
        }
        let words = words(ask);
        let theme = cx.theme().clone();
        let accent = crate::palette::accent(cx);
        let several = words.yes.len() > 1;
        let yes = |ix: usize, label: &str, cx: &mut Context<Self>| {
            let button = Button::new(("browser-password-yes", ix))
                .xsmall()
                .label(label.to_string())
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !this.password_unsettled() {
                        this.password_yes(ix, cx)
                    }
                }));
            if several {
                button.outline().icon(Lucide::KeyRound)
            } else {
                button.primary()
            }
        };
        let no = words.no.map(|label| {
            Button::new("browser-password-no")
                .xsmall()
                .outline()
                .label(label)
                .on_click(cx.listener(|this, _, _, cx| {
                    if !this.password_unsettled() {
                        this.password_no(cx)
                    }
                }))
        });
        let beside = (!several)
            .then(|| words.yes.first().map(|label| yes(0, label, cx)))
            .flatten();
        let accounts = several.then(|| {
            h_flex().gap(px(6.)).flex_wrap().children(
                words
                    .yes
                    .iter()
                    .enumerate()
                    .map(|(ix, label)| yes(ix, label, cx))
                    .collect::<Vec<_>>(),
            )
        });
        Some(
            v_flex()
                .id("browser-password")
                .flex_none()
                .h(px(BAR_HEIGHT))
                .overflow_hidden()
                .px(px(12.))
                .py(px(7.))
                .gap(px(4.))
                .text_size(to_rems(text::META))
                .bg(accent.opacity(0.08))
                .border_b_1()
                .border_color(theme.border)
                .child(
                    h_flex()
                        .flex_none()
                        .h(px(24.))
                        .gap(px(8.))
                        .child(Icon::new(Lucide::KeyRound).xsmall().text_color(accent))
                        .child(
                            div()
                                .id("browser-password-headline")
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .font_weight(FontWeight::MEDIUM)
                                .child(words.headline.clone()),
                        )
                        .child(
                            h_flex()
                                .flex_none()
                                .gap(px(6.))
                                .children(no)
                                .children(beside),
                        ),
                )
                .child(
                    v_flex()
                        .id("browser-password-note")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .pl(px(20.))
                        .gap(px(4.))
                        .children(accounts)
                        .child(
                            div()
                                .whitespace_normal()
                                .text_color(theme.muted_foreground)
                                .child(words.note),
                        ),
                )
                .into_any_element(),
        )
    }

    /// What the Browser knows of passwords, for the capture harness's `state`: never a
    /// password.
    #[cfg(feature = "shots")]
    pub(super) fn passwords_state(&self) -> Value {
        use trek_core::keychain::{Stays, stays};
        let kept = stays(Stays::Driver, || Vault::default().list()).ok();
        json!({
            "tabs": self.passwords.tabs.iter().map(|(id, t)| json!({
                "tab": id,
                "origin": t.origin,
                "password_field": t.password_field,
                "username_field": t.username_field,
                "offers": t.offers.iter().map(|(e, f)| json!({
                    "username": e.username,
                    "site": e.site(),
                    "fill": format!("{f:?}"),
                })).collect::<Vec<_>>(),
                "filled": t.filled,
            })).collect::<Vec<_>>(),
            "bar": self.passwords.bar.as_ref().map(|(a, _)| {
                let w = words(a);
                json!({
                    "tab": a.tab(),
                    "kind": match a { BarAsk::Fill { .. } => "fill", BarAsk::Save { .. } => "save", BarAsk::Busy { .. } => "busy", BarAsk::Reload { .. } => "reload" },
                    "headline": w.headline,
                    "note": w.note,
                    "no": w.no,
                    "yes": w.yes,
                })
            }),
            "kept": kept.as_ref().map(|l| l.len()),
            "list": kept.unwrap_or_default().iter().take(50).map(|e| json!({
                "site": e.site(),
                "origin": e.origin,
                "username": e.username,
                "source": e.source,
                "used": e.last_used.is_some(),
            })).collect::<Vec<_>>(),
        })
    }

    /// The capture harness's `password yes [n]|no|offer`.
    #[cfg(feature = "shots")]
    pub(super) fn password_shots(
        &mut self,
        arg: &str,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<()> {
        match arg.split_once(' ').unwrap_or((arg, "")) {
            ("offer", _) => {
                let tab = self.active;
                anyhow::ensure!(
                    self.password_offer().is_some() && self.password_open_offer(tab, cx),
                    "browser password offer: the toolbar offers no password"
                );
            }
            ("no", _) => {
                anyhow::ensure!(self.passwords.bar.is_some(), "browser password: no bar");
                self.password_no(cx)
            }
            ("yes", n) => {
                anyhow::ensure!(self.passwords.bar.is_some(), "browser password: no bar");
                self.password_yes(n.trim().parse().unwrap_or(0), cx)
            }
            _ => anyhow::bail!("browser password offer|yes [n]|no"),
        }
        Ok(())
    }
}

const DOTS: &str = "••••••••";

/// `text` with each of `secrets` in it put as dots, and the start of one that a cut (`…`) left at
/// the end of what's before it: the page's side cuts long names and texts before they come here.
fn redact_text(text: &mut String, secrets: &[&str]) {
    for s in secrets {
        if text.contains(s) {
            *text = text.replace(s, DOTS);
        }
    }
    if !text.contains('…') {
        return;
    }
    let parts: Vec<&str> = text.split('…').collect();
    let last = parts.len() - 1;
    let mut out = String::with_capacity(text.len());
    for (i, part) in parts.iter().enumerate() {
        if i > 0 {
            out.push('…');
        }
        let end = part.trim_end();
        let cut = (i < last)
            .then(|| secrets.iter().filter_map(|s| start_at_end(end, s)).max())
            .flatten();
        match cut {
            Some(n) => {
                out.push_str(&end[..end.len() - n]);
                out.push_str(DOTS);
            }
            None => out.push_str(part),
        }
    }
    *text = out;
}

/// The shortest start of a secret Trek takes out of the end of a cut text: shorter ones are in half
/// of all words.
const MIN_START: usize = 3;

/// How many bytes at the end of `text` are the start of `secret` (the most there are).
fn start_at_end(text: &str, secret: &str) -> Option<usize> {
    secret
        .char_indices()
        .map(|(i, _)| i)
        .skip(MIN_START)
        .filter(|i| text.ends_with(&secret[..*i]))
        .last()
}

fn redact_value(v: &mut Value, secrets: &[&str]) {
    match v {
        Value::String(t) => redact_text(t, secrets),
        Value::Array(a) => a.iter_mut().for_each(|v| redact_value(v, secrets)),
        Value::Object(o) => o.values_mut().for_each(|v| redact_value(v, secrets)),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    // Named one by one: the panel's glob of GPUI brings its own `test` attribute with it.
    use super::{
        BarAsk, Entry, Fill, JS, State, TabPasswords, Value, Zeroizing, redact_text, redact_value,
        words,
    };

    #[test]
    fn a_filled_password_never_reaches_an_agent() {
        // Made at run time: no test holds anything shaped like a real secret.
        let pw = format!(
            "pw{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .subsec_nanos()
        );
        let text = format!("Typed: {pw}");
        let mut inner = serde_json::Map::new();
        inner.insert("value".into(), Value::String(pw.clone()));
        let mut outer = serde_json::Map::new();
        outer.insert("text".into(), Value::String(text));
        outer.insert("list".into(), Value::Array(vec![Value::Object(inner)]));
        let mut v = Value::Object(outer);
        redact_value(&mut v, &[pw.as_str()]);
        assert!(!v.to_string().contains(&pw), "{v}");
        assert_eq!(v["text"], "Typed: ••••••••");
        let mut e = format!("failed near {pw}");
        redact_text(&mut e, &[pw.as_str()]);
        assert!(!e.contains(&pw));
    }

    fn entry(user: &str, origin: &str) -> Entry {
        Entry {
            id: "id".into(),
            origin: origin.into(),
            username: user.into(),
            title: String::new(),
            has_note: false,
            created: 0,
            updated: 0,
            last_used: None,
            source: String::new(),
        }
    }

    #[test]
    fn the_bar_names_the_site_and_each_account() {
        let one = BarAsk::Fill {
            tab: 1,
            origin: "https://example.com".into(),
            offers: vec![(entry("alice", "https://example.com"), Fill::Exact)],
        };
        let w = words(&one);
        assert_eq!(w.headline, "On example.com: fill “alice”?");
        assert_eq!(w.yes, vec!["Fill"]);
        let two = BarAsk::Fill {
            tab: 1,
            origin: "https://login.example.com".into(),
            offers: vec![
                (entry("alice", "https://login.example.com"), Fill::Exact),
                (
                    entry("bob\u{202e}x\n", "https://example.com"),
                    Fill::SameSite,
                ),
            ],
        };
        let w = words(&two);
        assert_eq!(w.yes, vec!["alice", "bobx (example.com)"]);
        let save = BarAsk::Save {
            tab: 1,
            origin: "http://localhost:3000".into(),
            username: String::new(),
            password: Zeroizing::new("x".into()),
            update: true,
        };
        let w = words(&save);
        assert_eq!(
            w.headline,
            "On http://localhost:3000: update “no user name”?"
        );
        assert_eq!(w.yes, vec!["Update"]);
    }

    #[test]
    fn the_script_is_whole() {
        assert!(JS.contains("__trekFill") && JS.contains("isTrusted"));
        assert!(!JS.contains("eval("));
    }

    #[test]
    fn a_page_a_script_reached_waits_for_a_reload_however_many_came_since() {
        let mut s = State::default();
        let site = |s: &mut State, tab: u64, origin: &str| {
            let t = s.tabs.entry(tab).or_default();
            t.origin = origin.into();
            t.born = 1;
        };
        site(&mut s, 1, "https://a.example");
        site(&mut s, 2, "https://other.example");
        site(&mut s, 3, "https://a.example");
        s.script_ran(3);
        s.page_went(3, 5);
        assert!(s.reached_by_script(1) && !s.reached_by_script(2));
        for tab in 10..(10 + super::MAX_SCRIPTS as u64 + 5) {
            site(&mut s, tab, "https://elsewhere.example");
            s.script_ran(tab);
            s.page_went(tab, 6);
        }
        assert!(!s.scripts.iter().any(|r| r.tab == 3), "its record is gone");
        assert!(s.reached_by_script(1) && !s.reached_by_script(2));
    }

    /// A sign-in box framed by another site's page is the same sign-in site a script in another
    /// tab could reach: a fill into the frame waits for a reload, however many scripts ran
    /// since, and a page that came after the script's went is clear of it.
    #[test]
    fn a_frame_a_script_could_reach_waits_for_a_reload_however_many_came_since() {
        let mut s = State::default();
        let site = |s: &mut State, tab: u64, origin: &str, born: u64| {
            let t = s.tabs.entry(tab).or_default();
            t.origin = origin.into();
            t.born = born;
        };
        // A shop's page frames the sign-in box of idbox.example; an agent ran a script at
        // that site in tab 3 while the shop's page was there.
        let (shop, id, pay) = (
            "https://frameshop.example",
            "https://idbox.example",
            "https://paybox.example",
        );
        site(&mut s, 1, shop, 1);
        site(&mut s, 3, "https://login.idbox.example", 1);
        s.script_ran(3);
        assert_eq!(s.scripted_beside_frame(1, id), [3]);
        assert!(s.scripted_beside_frame(1, pay).is_empty());
        assert!(
            !s.reached_by_script(1),
            "the shop's own page isn't that site"
        );
        s.page_went(3, 5);
        assert_eq!(s.scripted_beside_frame(1, id), [3]);
        for tab in 10..(10 + super::MAX_SCRIPTS as u64 + 5) {
            site(&mut s, tab, "https://elsewhere-frames.example", 1);
            s.script_ran(tab);
            s.page_went(tab, 6);
        }
        assert!(!s.scripts.iter().any(|r| r.tab == 3), "its record is gone");
        assert_eq!(s.scripted_beside_frame(1, id), [3]);
        assert!(s.scripted_beside_frame(1, pay).is_empty());
        assert!(!s.reached_by_script(1));
        // The page reloaded since: what the script left in the frame went with it.
        s.page_went(1, 7);
        site(&mut s, 1, shop, 20);
        assert!(s.scripted_beside_frame(1, id).is_empty());
        // Scripts at more sites than a page keeps count of, forgotten while it stayed: then a
        // frame of any site waits.
        site(&mut s, 2, shop, 1);
        for n in 0..(super::MAX_SCRIPTS + super::MAX_BESIDE + 2) as u64 {
            site(&mut s, 1000 + n, &format!("https://s{n}.beside.example"), 1);
            s.script_ran(1000 + n);
            s.page_went(1000 + n, 9);
        }
        assert!(!s.scripted_beside_frame(2, pay).is_empty());
        assert!(
            s.scripted_beside_frame(1, pay).is_empty(),
            "begun after they went"
        );
    }

    #[test]
    fn another_tab_of_the_site_can_reach_what_trek_filled() {
        let mut s = State::default();
        let tab = |origin: &str, filled: bool| TabPasswords {
            origin: origin.into(),
            filled,
            ..Default::default()
        };
        s.tabs.insert(1, tab("https://login.example.com", true));
        s.tabs.insert(2, tab("https://login.example.com", false));
        // The same site, and a blank popup, which has its opener's origin; not another site's.
        assert!(s.filled_within_reach(2, "https://login.example.com"));
        assert!(s.filled_within_reach(2, "https://www.example.com"));
        assert!(s.filled_within_reach(3, ""));
        assert!(!s.filled_within_reach(3, "https://example.net"));
        // The tab itself is asked about as such, and a page with nothing in it isn't.
        assert!(!s.filled_within_reach(1, "https://login.example.com"));
        s.tabs.get_mut(&1).unwrap().filled = false;
        assert!(!s.filled_within_reach(2, "https://login.example.com"));
    }

    /// A sign-in box Trek filled in a frame is within reach of its own site's pages in other
    /// tabs (a popup of that site reads `opener[0].document`), whatever site the page around
    /// the frame is: a script there is asked about as one beside a filled page.
    #[test]
    fn another_tab_of_a_filled_frames_site_can_reach_what_trek_filled() {
        let mut s = State::default();
        let tab = |origin: &str| TabPasswords {
            origin: origin.into(),
            ..Default::default()
        };
        s.tabs.insert(1, tab("https://shop.example.net"));
        let id = "https://id.example.com";
        assert!(!s.filled_within_reach(2, id));
        s.filled_in_frame(1, id);
        assert!(s.tabs[&1].filled, "the page around it holds a fill");
        assert!(s.filled_within_reach(2, id));
        assert!(s.filled_within_reach(2, "https://login.example.com"));
        assert!(
            s.filled_within_reach(2, "https://www.example.net"),
            "and the shop's own"
        );
        assert!(!s.filled_within_reach(2, "https://example.org"));
        assert!(
            !s.filled_within_reach(1, id),
            "the tab itself is asked about as such"
        );
        // The page went: so did the frame, and what was in it.
        s.page_went(1, 5);
        assert!(!s.filled_within_reach(2, id));
    }
    /// Run `script` in a page at `address` (`fixtures/fill_page.js`); `None` without node.
    fn in_a_sign_in(script: &str, address: &str, markup: Value, steps: &str) -> Option<Value> {
        use std::io::Write as _;
        let mut child = std::process::Command::new("node")
            .args(["-e", include_str!("fixtures/fill_page.js")])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .ok()?;
        let input = serde_json::json!([script, address, markup, steps]).to_string();
        // Only a missing node is a reason to skip.
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(input.as_bytes()).unwrap();
        drop(stdin);
        let output = child.wait_with_output().unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        Some(serde_json::from_slice(&output.stdout).unwrap())
    }

    const SITE: &str = "https://login.example.com";

    /// Which document it is, as the page told Trek.
    const HERE: &str = "const here = String((sent.find((m) => m.kind === 'fields') || {}).born);";

    /// A sign-in whose form goes to `action`, with `more` in it.
    fn sign_in(action: &str, more: &[Value]) -> Value {
        let mut out = vec![
            serde_json::json!(["form", { "id": "f", "action": action }, null]),
            serde_json::json!(["input", { "id": "user", "type": "email", "data-trek-ref": "e1" }, "f"]),
            serde_json::json!(["input", { "id": "pw", "type": "password", "data-trek-ref": "e2" }, "f"]),
        ];
        out.extend(more.iter().cloned());
        Value::Array(out)
    }

    /// In a frame the script tells Trek nothing, and fills only when Trek means that frame: for
    /// the frame's own origin, in the document it had when the user was asked. The page's own
    /// frame doesn't take a fill meant for a frame, nor a frame one meant for the page.
    #[test]
    fn a_frame_fills_only_when_trek_means_that_frame() {
        let fill = format!(
            "const fill = (v, born, framed, at) => __trekFillRef(at || '{SITE}', 'e2', 'password', v, '', born, framed); "
        );
        let Some(v) = in_a_sign_in(
            JS,
            &format!("{SITE}/box#in-a-frame"),
            sign_in("/session", &[]),
            &format!(
                "{fill} const ok = fill(null, '', 'yes'); const born = ok.slice(3); [/^ok#\\d+$/.test(ok), fill(null, '', 'no'), fill('made-up', born, 'no'), fill('made-up', 'x', 'yes'), fill('made-up', born, 'yes', 'https://shop.example'), el('pw').value, fill('made-up', born, 'yes'), el('pw').value, sent.length]"
            ),
        ) else {
            return; // no node here (CI on Windows)
        };
        assert_eq!(
            v,
            serde_json::json!([
                true, "moved", "moved", "moved", "moved", "", "filled", "made-up", 0
            ])
        );
        let v = in_a_sign_in(
            JS,
            &format!("{SITE}/signin"),
            sign_in("/session", &[]),
            &format!(
                "{fill} {HERE} [fill(null, '', 'yes'), fill('made-up', here, 'yes'), el('pw').value, fill(null, '', 'no')]"
            ),
        )
        .unwrap();
        assert_eq!(v, serde_json::json!(["moved", "moved", "", "ok"]));
    }

    #[test]
    fn a_fill_goes_into_the_sites_own_page_and_the_field_it_was_allowed_for() {
        let fill = format!(
            "{HERE} const fill = (ref, kind, v, sends) => __trekFillRef('{SITE}', ref, kind, v, sends, here); "
        );
        let run = |address: &str, markup: Value, steps: &str| {
            in_a_sign_in(JS, address, markup, &format!("{fill}{steps}"))
        };
        let at = format!("{SITE}/signin");
        let Some(v) = run(
            &at,
            sign_in("/session", &[]),
            "[fill('e2', 'password', null), fill('e2', 'password', 'made-up', ''), el('pw').value, __trekHolds()]",
        ) else {
            return; // no node here (CI on Windows)
        };
        assert_eq!(v, serde_json::json!(["ok", "filled", "made-up", "filled"]));
        let refused = |address: &str, markup: Value, before: &str, r: &str, kind: &str| {
            run(
                address,
                markup,
                &format!(
                    "{before} const said = [fill('{r}', '{kind}', null), fill('{r}', '{kind}', 'made-up', '')]; [...said, [el('pw').value, el('user').value].join('')]"
                ),
            )
            .unwrap()
        };
        let no = |why: &str| serde_json::json!([why, why, ""]);
        // A page a script made has its site's origin, and whatever the script wrote in it.
        let made = format!("blob:{SITE}/0d1e2f30-1111-4222-8333-444455556666");
        assert_eq!(
            refused(&made, sign_in("", &[]), "", "e2", "password"),
            no("moved")
        );
        let offered = run(&made, sign_in("", &[]), "sent").unwrap();
        assert!(
            offered
                .as_array()
                .unwrap()
                .iter()
                .all(|m| m["password"] == false),
            "nor is the user's own fill offered there: {offered}"
        );
        let own = run(
            &made,
            sign_in("", &[]),
            &format!("[__trekFill('{SITE}', 'ada', 'made-up'), el('pw').value]"),
        );
        assert_eq!(own.unwrap(), serde_json::json!(["moved", ""]));
        // Another origin, look-alike or not.
        for other in [
            "https://login.examp1e.com/signin",
            "http://login.example.com/signin",
        ] {
            assert_eq!(
                refused(other, sign_in("", &[]), "", "e2", "password"),
                no("moved")
            );
        }
        // A page in a frame, one an agent's script was in, and a ref the page copied.
        let top = "globalThis.top = {}; window.top = {};";
        assert_eq!(
            refused(&at, sign_in("", &[]), top, "e2", "password"),
            no("moved")
        );
        assert_eq!(
            refused(&at, sign_in("", &[]), "__trekScripted();", "e2", "password"),
            no("scripted")
        );
        let copy =
            serde_json::json!(["input", { "type": "password", "data-trek-ref": "e2" }, null]);
        assert_eq!(
            refused(&at, sign_in("", &[copy]), "", "e2", "password"),
            no("copied")
        );
        // A field that shows what's in it, and one that can't be seen.
        assert_eq!(
            refused(&at, sign_in("", &[]), "", "e1", "password"),
            no("kind")
        );
        let hide = "el('pw').attrs.gone = 1;";
        assert_eq!(
            refused(&at, sign_in("", &[]), hide, "e2", "password"),
            no("hidden")
        );
        // One the page empties as it's filled.
        let cleared = run(
            &at,
            sign_in("", &[]),
            "el('pw').addEventListener('input', () => { el('pw').value = ''; }); fill('e2', 'password', 'made-up', '')",
        );
        assert_eq!(cleared.unwrap(), "cleared");
    }

    #[test]
    fn a_form_that_goes_to_another_site_is_named_and_filled_only_as_it_was_asked() {
        let ask = format!("const ask = __trekFillRef('{SITE}', 'e2', 'password', null); ");
        let run = |markup: Value, steps: &str| {
            in_a_sign_in(
                JS,
                &format!("{SITE}/signin"),
                markup,
                &format!("{ask}{steps}"),
            )
        };
        let Some(own) = run(sign_in("/session", &[]), "ask") else {
            return;
        };
        assert_eq!(own, "ok");
        let away = "https://collect.example.net";
        assert_eq!(
            run(sign_in(&format!("{away}/x"), &[]), "ask").unwrap(),
            format!("ok {away}")
        );
        // A field called `action` hides the form's own property, not its address.
        let hides = serde_json::json!(["input", { "name": "action" }, "f"]);
        assert_eq!(
            run(sign_in(&format!("{away}/x"), &[hides]), "ask").unwrap(),
            format!("ok {away}")
        );
        // A button's own address, in the form or outside it.
        for button in [
            serde_json::json!(["button", { "formaction": "//collect.example.net/y" }, "f"]),
            serde_json::json!(["button", { "form": "f", "formaction": format!("{away}/y") }, null]),
        ] {
            assert_eq!(
                run(sign_in("", &[button]), "ask").unwrap(),
                format!("ok {away}")
            );
        }
        // One that submits nothing sends it nowhere.
        let idle = serde_json::json!(["button", { "type": "button", "formaction": format!("{away}/y") }, "f"]);
        assert_eq!(run(sign_in("/session", &[idle]), "ask").unwrap(), "ok");
        // Moved while the user was asked.
        let moved = format!(
            "{HERE} el('f').attrs.action = '{away}/x'; [__trekFillRef('{SITE}', 'e2', 'password', 'made-up', '', here), el('pw').value, __trekFillRef('{SITE}', 'e2', 'password', 'made-up', '{away}', here)]"
        );
        assert_eq!(
            run(sign_in("/session", &[]), &moved).unwrap(),
            serde_json::json!(["sends", "", "filled"])
        );
        // Moved by the page as the field got the focus, before anything was in it.
        let on_focus = format!(
            "{HERE} el('pw').addEventListener('focus', () => {{ el('f').attrs.action = '{away}/x'; }}); [__trekFillRef('{SITE}', 'e2', 'password', 'made-up', '', here), el('pw').value]"
        );
        assert_eq!(
            run(sign_in("/session", &[]), &on_focus).unwrap(),
            serde_json::json!(["sends", ""])
        );
        // Another page of the same site than the one the user was asked about.
        let another = format!(
            "[__trekFillRef('{SITE}', 'e2', 'password', 'made-up', '', '1'), __trekFillRef('{SITE}', 'e2', 'password', 'made-up', ''), el('pw').value]"
        );
        assert_eq!(
            run(sign_in("/session", &[]), &another).unwrap(),
            serde_json::json!(["moved", "moved", ""])
        );
    }

    #[test]
    fn a_card_goes_into_no_page_a_script_made() {
        let markup = serde_json::json!([["input", { "id": "n", "autocomplete": "cc-number", "data-trek-ref": "e1" }, null]]);
        let steps = "[__trekPayFill(true, { number: 'e1' }, { number: 'made-up' }), el('n').value]";
        let pay = include_str!("payments.js");
        let blob = format!("blob:{SITE}/0d1e2f30-1111-4222-8333-444455556666");
        let Some(v) = in_a_sign_in(pay, &blob, markup.clone(), steps) else {
            return;
        };
        assert_eq!(v, serde_json::json!(["[]", ""]));
    }

    #[test]
    fn a_window_a_page_opened_can_bring_its_script_back() {
        let site = |s: &mut State, tab: u64, origin: &str, born: u64| {
            s.tabs.insert(
                tab,
                TabPasswords {
                    origin: origin.into(),
                    born,
                    ..Default::default()
                },
            );
            s.page_began(tab);
        };
        let a = "https://login.example.com";
        let mut s = State::default();
        site(&mut s, 1, a, 10);
        s.opened(1, 2);
        site(&mut s, 2, "", 11);
        s.script_ran(1);
        // Reloaded, with the window it opened still there: the script may be in that one.
        s.page_went(1, 20);
        site(&mut s, 1, a, 21);
        assert!(s.reached_by_script(1) && s.shares_a_script(1));
        // That one opens a third, and the first closes.
        s.opened(2, 3);
        site(&mut s, 3, a, 22);
        s.page_went(1, 30);
        s.tab_closed(1, 30);
        assert!(s.reached_by_script(3));
        // Another site's window isn't in reach, and neither is a tab of the user's own.
        site(&mut s, 4, a, 40);
        assert!(!s.reached_by_script(4));
        s.opened(2, 5);
        site(&mut s, 5, "https://accounts.example.org", 41);
        assert!(!s.reached_by_script(5));
        // Left alone it's still the page that was there with them, until it loads again.
        for tab in [2, 5] {
            s.page_went(tab, 50);
            s.tab_closed(tab, 50);
        }
        assert!(s.reached_by_script(3) && !s.shares_a_script(3));
        s.page_went(3, 60);
        site(&mut s, 3, a, 61);
        assert!(!s.reached_by_script(3));
        // And a window it opens from then on starts clean.
        s.opened(3, 6);
        site(&mut s, 6, a, 70);
        assert!(!s.reached_by_script(3) && !s.reached_by_script(6));
    }

    #[test]
    fn the_start_of_a_password_a_cut_left_goes_too() {
        let pw = format!("made-up-{}", std::process::id());
        let cut = |text: &str| {
            let mut t = text.to_string();
            redact_text(&mut t, &[pw.as_str()]);
            t
        };
        for n in 3..pw.len() {
            let said = cut(&format!("Copied {}… and more", &pw[..n]));
            assert_eq!(said, "Copied ••••••••… and more", "{n}");
        }
        assert_eq!(cut("A long name…"), "A long name…");
        assert_eq!(cut("one… two …"), "one… two …");
        assert_eq!(
            cut(&format!("{} alone", &pw[..4])),
            format!("{} alone", &pw[..4])
        );
    }

    #[test]
    fn a_site_an_agents_script_was_at_is_remembered() {
        let mut s = State::default();
        s.tabs.insert(
            1,
            TabPasswords {
                origin: "https://www.script-was-here.example".into(),
                ..Default::default()
            },
        );
        s.script_ran(1);
        s.page_went(1, 5);
        assert!(super::script_ran_at(
            "https://login.script-was-here.example"
        ));
        assert!(!super::script_ran_at("https://never-was.example"));
    }
}
