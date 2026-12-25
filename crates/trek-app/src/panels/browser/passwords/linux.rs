//! Saved passwords in the Browser, Linux's part: how `passwords.js` gets into a page, how what it
//! says comes out, and how Trek runs a line in it. WebKitGTK's script worlds, by name.
//!
//! WebKitGTK gives a message its text and nothing else, and a page shares its message handler with
//! the popups it opened. So Trek's script says where it is and which document it is in, which only
//! that script can say (the handler is in Trek's world alone). A page alone on its handler has its
//! messages; of several, the one whose view is there and that has that document.
//!
//! Only the page's own document: WebKitGTK doesn't say which site a frame in it is.

use super::super::{Msg, frames, webkitgtk};
use super::{HANDLER, WORLD, document_key};
use async_channel::{Receiver, Sender};
use gtk::glib;
use javascriptcore::ValueExt as _;
use serde_json::Value;
use std::cell::RefCell;
use std::collections::VecDeque;
use webkit2gtk::{
    UserContentInjectedFrames, UserContentManager, UserContentManagerExt as _, UserScript,
    UserScriptInjectionTime, WebView, WebViewExt as _,
};
use wry::WebViewExtUnix as _;
use zeroize::Zeroizing;

/// A frame of a page, to fill in: there are none.
#[derive(Clone)]
pub enum Frame {}

pub fn take_frame(_tab: u64, _key: &str) -> Option<Frame> {
    None
}

/// The most documents remembered with their tab (`WHOSE`).
const REMEMBERED: usize = 64;

thread_local! {
    /// Which tab a document is in, where several pages share a handler; the newest last.
    static WHOSE: RefCell<VecDeque<(String, u64)>> = const { RefCell::new(VecDeque::new()) };
}

/// Run `sources` in every document of view `wv` and of the popups its pages open, in Trek's world,
/// and hand what they say to the panel of the tab it's from.
pub fn install(wv: &wry::WebView, _tab: u64, sources: [&str; 2], _tx: Sender<Msg>) {
    let Some(manager) = wv.webview().user_content_manager() else {
        return;
    };
    // There already: a popup's page has its opener's.
    if !manager.register_script_message_handler_in_world(HANDLER, WORLD) {
        return;
    }
    manager.connect_script_message_received(Some(HANDLER), |manager, message| {
        if let Some(body) = message.js_value() {
            heard(manager, Zeroizing::new(body.to_string()));
        }
    });
    for source in sources {
        manager.add_script(&UserScript::for_world(
            source,
            UserContentInjectedFrames::TopFrame,
            UserScriptInjectionTime::Start,
            WORLD,
            &[],
            &[],
        ));
    }
}

/// A page that may have sent a message.
struct Page {
    tab: u64,
    view: WebView,
    tx: Sender<Msg>,
}

fn heard(manager: &UserContentManager, body: Zeroizing<String>) {
    if body.len() > 64 * 1024 {
        return;
    }
    let Ok(said) = serde_json::from_str::<Value>(&body) else {
        return;
    };
    let (Some(at), Some(document)) = (said["at"].as_str(), document_key(&said["document"])) else {
        return;
    };
    let pages = webkitgtk::pages_on(manager);
    let alone = pages.len() == 1;
    // The pages that are where the script says it is, by WebKitGTK's own account.
    let there: Vec<Page> = pages
        .into_iter()
        .filter(|(.., page, _)| super::tab_is_at(page, at))
        .map(|(tab, view, _, tx)| Page { tab, view, tx })
        .collect();
    let origin = at.to_string();
    let known = WHOSE.with_borrow(|w| w.iter().find(|(d, _)| *d == document).map(|(_, t)| *t));
    if alone || known.is_some() {
        let its = there.iter().find(|p| alone || Some(p.tab) == known);
        return its
            .into_iter()
            .for_each(|p| hand_over(p, origin.clone(), body.clone()));
    }
    // One of several, which needn't be there itself (a `blob:` page has its maker's origin): the
    // one whose document it is says so.
    for page in there {
        let (origin, body, document) = (origin.clone(), body.clone(), document.clone());
        let args = [("d", document.as_str())];
        let answer = run(
            &page.view,
            "return globalThis.__trekIs ? globalThis.__trekIs(d) : 'no';",
            &args,
        );
        glib::MainContext::default().spawn_local(async move {
            if answer.recv().await.as_deref() != Ok("yes") {
                return;
            }
            WHOSE.with_borrow_mut(|w| {
                w.retain(|(d, _)| *d != document);
                if w.len() >= REMEMBERED {
                    w.pop_front();
                }
                w.push_back((document, page.tab));
            });
            // It may have gone on to another site meanwhile.
            if super::tab_is_at(&webkitgtk::address(page.tab), &origin) {
                hand_over(&page, origin, body);
            }
        });
    }
}

fn hand_over(page: &Page, origin: String, body: Zeroizing<String>) {
    let _ = page.tx.try_send(Msg::Password {
        tab: page.tab,
        origin,
        frame: None,
        body,
    });
}

/// Run `script` (with `args` as its named arguments) in Trek's passwords world of the page's own
/// document; its answer as text ("" when there was none).
pub fn in_world(
    wv: &wry::WebView,
    _frame: Option<&Frame>,
    script: &str,
    args: &[(&str, &str)],
) -> Receiver<String> {
    run(&wv.webview(), script, args)
}

fn run(view: &WebView, script: &str, args: &[(&str, &str)]) -> Receiver<String> {
    let (tx, rx) = async_channel::bounded(1);
    let named = glib::VariantDict::new(None);
    for (name, value) in args {
        named.insert(name, value);
    }
    view.call_async_javascript_function(
        script,
        Some(&named.end()),
        Some(WORLD),
        None,
        None::<&gtk::gio::Cancellable>,
        move |answer| {
            let text = answer.ok().filter(|v| v.is_string());
            let _ = tx.try_send(text.map(|v| v.to_str().to_string()).unwrap_or_default());
        },
    );
    rx
}

pub fn in_agents_frame(
    _wv: &wry::WebView,
    _frame: &frames::Frame,
    _script: &str,
    _args: &[(&str, &str)],
) -> Receiver<String> {
    let (tx, rx) = async_channel::bounded(1);
    let _ = tx.try_send(String::new());
    rx
}
