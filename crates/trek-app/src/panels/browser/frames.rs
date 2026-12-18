//! Frames from other sites, for browser use: a sign-in box, a payment form or a captcha is often
//! a frame from another site than the page around it, and the page's own script world can't
//! read into it. Trek runs its commands (`agent.js`) in such a frame too, in its own script world
//! there, and `agent.rs` puts what they read under the frame's element in the outline, with refs
//! that say which frame they're in (`f3e12`: frame 3's `e12`).
//!
//! What a frame is comes from the engine, never from the page:
//!
//! - macOS: a user script of Trek's (`frames.js`) runs in every frame as its document begins, in
//!   Trek's world, and posts that document's key; WebKit hands the handler the frame itself
//!   (`WKFrameInfo`) and its origin with the message, and
//!   `evaluateJavaScript:inFrame:inContentWorld:` runs Trek's script there.
//! - Windows: the DevTools protocol lists the page's frames (`Page.getFrameTree`) with their
//!   origins, and makes Trek's world in each (`Page.createIsolatedWorld`), as `isolated.rs` does
//!   for the page itself. A frame WebView2 keeps in a process of its own (another site's, not
//!   only another origin's) isn't in the page's list: the protocol attaches to each as it comes
//!   (`Target.setAutoAttach`, from the first time an agent reads the tab), and it's asked for
//!   its own frames, and run in, through its own session.
//! - Linux: WebKitGTK runs a script in a page's main frame only, so there are none.
//!
//! A frame's number is kept while its document is: a frame that has gone to another page gets a
//! new one, and refs from the old one name nothing. No two frames share a number, in whichever
//! tab: a ref read in one tab names nothing in another.

// Linux keeps the numbering (and its test) and nothing that uses it.
#![cfg_attr(not(any(target_os = "macos", windows)), allow(dead_code))]

use super::isolated;
use std::cell::RefCell;
use std::collections::HashMap;

/// Whether this platform reads frames from other sites at all.
pub const READS: bool = cfg!(any(target_os = "macos", windows));

/// The most frames kept for a tab (a page of adverts has dozens; the oldest go first).
const KEPT: usize = 64;

/// A frame of a tab's page that Trek can run its script in.
#[derive(Clone)]
pub struct Frame {
    /// Its number in refs, kept while its document is.
    pub n: u32,
    /// Its origin, as the engine gave it.
    pub origin: String,
    handle: Handle,
}

#[cfg(target_os = "macos")]
#[derive(Clone)]
struct Handle {
    /// Its document's key (`frames.js`).
    key: String,
    info: objc2::rc::Retained<objc2_web_kit::WKFrameInfo>,
}

#[cfg(windows)]
#[derive(Clone)]
struct Handle {
    /// The DevTools protocol's id for the frame.
    id: String,
    /// The protocol's session for the process the frame is in, when that isn't the page's own.
    session: Option<String>,
}

#[cfg(not(any(target_os = "macos", windows)))]
#[derive(Clone)]
struct Handle;

impl Frame {
    /// A script expression that's true while the frame still holds the document it had when
    /// Trek heard of it: a command meant for one document does nothing in the next.
    pub fn still(&self) -> String {
        #[cfg(target_os = "macos")]
        {
            format!(
                "globalThis.__trekFrameKey === {}",
                serde_json::Value::from(self.handle.key.as_str())
            )
        }
        // The frame's document is named by the protocol (`live` lists it afresh each time); the
        // script checks it's still at the origin the protocol gave (one all its own reads as
        // "null" to a script).
        #[cfg(windows)]
        {
            let origin = match self.origin.as_str() {
                "" => "null",
                origin => origin,
            };
            format!("location.origin === {}", serde_json::Value::from(origin))
        }
        #[cfg(not(any(target_os = "macos", windows)))]
        {
            "false".to_string()
        }
    }
}

/// A tab's frames: each with what names its document (macOS: its key; Windows: the protocol's
/// frame and loader ids).
#[derive(Default)]
struct TabFrames {
    /// The top document's key: another one means a new page, whose frames are all new.
    #[cfg(target_os = "macos")]
    top: String,
    frames: Vec<(String, Frame)>,
    /// The frame an agent last aimed a tool at, by its ref (`acted`).
    acted: Option<u32>,
}

thread_local! {
    /// The last frame number given, in any tab.
    static LAST: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

impl TabFrames {
    /// The frame whose document `identity` names, numbered now if it's new.
    fn note(&mut self, identity: String, origin: String, handle: Handle) {
        if let Some((_, had)) = self.frames.iter_mut().find(|(i, _)| *i == identity) {
            had.origin = origin;
            had.handle = handle;
            return;
        }
        let n = LAST.with(|last| {
            last.set(last.get().wrapping_add(1).max(1));
            last.get()
        });
        let frame = Frame { n, origin, handle };
        self.frames.push((identity, frame));
        if self.frames.len() > KEPT {
            self.frames.remove(0);
        }
    }
}

thread_local! {
    /// Each tab's frames. The views' thread's alone.
    static TABS: RefCell<HashMap<u64, TabFrames>> = RefCell::default();
}

/// Tab `tab` is closed.
pub fn forget(tab: u64) {
    TABS.with(|t| t.borrow_mut().remove(&tab));
    #[cfg(windows)]
    win::forget(tab);
}

/// Frame `n` of tab `tab` has gone (its document was replaced, or the frame taken away).
pub fn gone(tab: u64, n: u32) {
    TABS.with(|t| {
        if let Some(tab) = t.borrow_mut().get_mut(&tab) {
            tab.frames.retain(|(_, f)| f.n != n);
        }
    });
}

/// An agent aimed a tool at frame `n` of tab `tab`, by a ref in it: the frame it works in now.
pub fn acted(tab: u64, n: u32) {
    TABS.with(|t| {
        if let Some(tab) = t.borrow_mut().get_mut(&tab) {
            tab.acted = Some(n);
        }
    });
}

/// The frame of tab `tab` an agent last aimed a tool at, while that frame's document is there.
pub fn last_acted(tab: u64) -> Option<u32> {
    TABS.with(|t| {
        let t = t.borrow();
        let tab = t.get(&tab)?;
        tab.acted
            .filter(|n| tab.frames.iter().any(|(_, f)| f.n == *n))
    })
}

/// An origin as the engine wrote it, or nothing for one that names no site: a frame with an
/// origin all its own (sandboxed, or made from a `data:` address), which WebKit gives no scheme
/// or host and the DevTools protocol writes as `://`.
fn sited(origin: String) -> String {
    match origin.split_once("://") {
        Some((scheme, host)) if !scheme.is_empty() && !host.is_empty() => origin,
        _ => String::new(),
    }
}

/// The frames Trek has for tab `tab` (macOS: those that said they're there).
fn kept(tab: u64) -> Vec<Frame> {
    TABS.with(|t| {
        t.borrow()
            .get(&tab)
            .map(|t| t.frames.iter().map(|(_, f)| f.clone()).collect())
            .unwrap_or_default()
    })
}

/// The frames of the page tab `tab` shows, as they are now, handed to `done`. They may be of
/// the page's own site too: each says so itself when asked (`agent.js`, `where`).
#[cfg(target_os = "macos")]
pub fn live(_wv: &wry::WebView, tab: u64, done: Box<dyn FnOnce(Vec<Frame>)>) {
    done(kept(tab));
}

#[cfg(windows)]
pub fn live(wv: &wry::WebView, tab: u64, done: Box<dyn FnOnce(Vec<Frame>)>) {
    use std::cell::Cell;
    use std::rc::Rc;
    use wry::WebViewExtWindows as _;
    let webview = wv.webview();
    let asking = webview.clone();
    win::attached(
        &webview,
        tab,
        Box::new(move |sessions| {
            // The page's own process, and each process a frame of it is kept in.
            let asked: Vec<Option<String>> = std::iter::once(None)
                .chain(sessions.into_iter().map(Some))
                .collect();
            let found = Rc::new(RefCell::new(Vec::<(String, String, Handle)>::new()));
            let left = Rc::new(Cell::new(asked.len()));
            let done = Rc::new(Cell::new(Some(done)));
            for session in asked {
                let (found, left, done) = (found.clone(), left.clone(), done.clone());
                let own = session.clone();
                win::cdp_in(
                    &asking,
                    session.as_deref(),
                    "Page.getFrameTree",
                    "{}".into(),
                    Box::new(move |tree| {
                        if let Some(tree) = &tree {
                            // The page's own frame isn't one; another process's first frame is.
                            let mut list = vec![];
                            listed(&tree["frameTree"], own.is_none(), &mut list);
                            found.borrow_mut().extend(list.into_iter().map(
                                |(identity, origin, id)| {
                                    let session = own.clone();
                                    (identity, origin, Handle { id, session })
                                },
                            ));
                        }
                        left.set(left.get().saturating_sub(1));
                        if left.get() > 0 {
                            return;
                        }
                        let Some(done) = done.take() else { return };
                        let found = held_once(found.take());
                        TABS.with(|t| {
                            let mut t = t.borrow_mut();
                            let tab = t.entry(tab).or_default();
                            // A frame the protocol doesn't list any more is gone, and so is one
                            // whose document was replaced (another loader id).
                            tab.frames.retain(|(identity, _)| {
                                found.iter().any(|(i, _, _)| i == identity)
                            });
                            for (identity, origin, handle) in found {
                                tab.note(identity, origin, handle);
                            }
                        });
                        done(kept(tab));
                    }),
                );
            }
        }),
    );
}

/// `found` with each frame once: one that the page's own process names and another process
/// holds is that process's to run in.
#[cfg(windows)]
fn held_once(mut found: Vec<(String, String, Handle)>) -> Vec<(String, String, Handle)> {
    let apart: Vec<String> = found
        .iter()
        .filter(|(_, _, h)| h.session.is_some())
        .map(|(_, _, h)| h.id.clone())
        .collect();
    found.retain(|(_, _, h)| h.session.is_some() || !apart.contains(&h.id));
    found
}

/// The frames under `node` of the protocol's frame tree (`top`: the page's own frame, which
/// isn't one), each as what names its document, its origin and its frame id.
#[cfg(any(windows, test))]
fn listed(node: &serde_json::Value, top: bool, out: &mut Vec<(String, String, String)>) {
    let frame = &node["frame"];
    if !top && let (Some(id), Some(loader)) = (frame["id"].as_str(), frame["loaderId"].as_str()) {
        out.push((
            format!("{id} {loader}"),
            sited(
                frame["securityOrigin"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string(),
            ),
            id.to_string(),
        ));
    }
    for child in node["childFrames"].as_array().into_iter().flatten() {
        listed(child, false, out);
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
pub fn live(_wv: &wry::WebView, _tab: u64, done: Box<dyn FnOnce(Vec<Frame>)>) {
    done(vec![]);
}

/// Run `script` in Trek's world of `frame`, in the page `wv` shows, and hand `done` its value as
/// text: nothing for a frame that isn't there any more.
#[cfg(target_os = "macos")]
pub fn eval(
    wv: &wry::WebView,
    frame: &Frame,
    script: &str,
    done: isolated::Done,
) -> Result<(), String> {
    isolated::eval_in(wv, Some(&frame.handle.info), script, done)
}

#[cfg(windows)]
pub fn eval(
    wv: &wry::WebView,
    frame: &Frame,
    script: &str,
    done: isolated::Done,
) -> Result<(), String> {
    use serde_json::json;
    use wry::WebViewExtWindows as _;
    let webview = wv.webview();
    let for_run = webview.clone();
    let script = script.to_string();
    let session = frame.handle.session.clone();
    let params = json!({ "frameId": frame.handle.id, "worldName": isolated::WORLD }).to_string();
    win::cdp_in(
        &webview,
        frame.handle.session.as_deref(),
        "Page.createIsolatedWorld",
        params,
        Box::new(move |made| {
            let Some(context) = made.as_ref().and_then(|m| m["executionContextId"].as_i64()) else {
                return done(String::new());
            };
            let params =
                json!({ "expression": script, "contextId": context, "returnByValue": true })
                    .to_string();
            win::cdp_in(
                &for_run,
                session.as_deref(),
                "Runtime.evaluate",
                params,
                Box::new(move |ran| {
                    let text = match ran {
                        Some(ran) if !ran["exceptionDetails"].is_object() => ran["result"]["value"]
                            .as_str()
                            .unwrap_or_default()
                            .to_string(),
                        _ => String::new(),
                    };
                    done(text);
                }),
            );
        }),
    );
    Ok(())
}

#[cfg(not(any(target_os = "macos", windows)))]
pub fn eval(
    _wv: &wry::WebView,
    _frame: &Frame,
    _script: &str,
    _done: isolated::Done,
) -> Result<(), String> {
    Err("Trek can't run a script in a frame on this platform.".into())
}

#[cfg(target_os = "macos")]
pub use mac::{in_passwords_world, install, origin_of};

/// The frames WebView2 keeps in processes of their own: the DevTools protocol attaches to each
/// (a session of its own), and a call names the session it's for.
#[cfg(windows)]
mod win {
    use super::isolated;
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;
    use std::rc::Rc;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2, ICoreWebView2_11, ICoreWebView2DevToolsProtocolEventReceiver,
    };
    use webview2_com::{
        CallDevToolsProtocolMethodCompletedHandler, DevToolsProtocolEventReceivedEventHandler,
    };
    use windows_61::core::{HSTRING, Interface as _, PWSTR};

    /// Attach to each frame kept in another process, as it comes and without holding it up,
    /// with a session of its own (`flatten`) and to nothing else (a worker stays as it is).
    const ATTACH: &str = r#"{"autoAttach":true,"waitForDebuggerOnStart":false,"flatten":true,"filter":[{"type":"iframe","exclude":false},{"exclude":true}]}"#;
    /// The same with no filter, for a runtime whose protocol knows none: what else it attaches
    /// to then (a worker) is left alone (`attached` takes frames only).
    const ATTACH_ALL: &str = r#"{"autoAttach":true,"waitForDebuggerOnStart":false,"flatten":true}"#;

    /// A tab's frames in processes of their own: each one's protocol session.
    struct Watched {
        sessions: Rc<RefCell<Vec<String>>>,
        /// Kept while the tab is: its handlers go with it.
        _receivers: Vec<ICoreWebView2DevToolsProtocolEventReceiver>,
    }

    thread_local! {
        /// The tabs an agent has read frames in. The views' thread's alone.
        static WATCHED: RefCell<HashMap<u64, Watched>> = RefCell::default();
    }

    pub fn forget(tab: u64) {
        WATCHED.with(|w| w.borrow_mut().remove(&tab));
    }

    /// What a protocol event said, as JSON.
    fn said(
        args: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2DevToolsProtocolEventReceivedEventArgs,
    ) -> Option<serde_json::Value> {
        let mut text = PWSTR::null();
        // SAFETY: the event's own arguments, on the view's thread, during the event.
        unsafe { args.ParameterObjectAsJson(&mut text) }.ok()?;
        serde_json::from_str(&webview2_com::take_pwstr(text)).ok()
    }

    /// Have the protocol attach to the frames tab `tab`'s page keeps in processes of their own
    /// (from the first time this is asked of the tab), and hand `then` the sessions of those
    /// there now. The protocol attaches to the ones already there before it answers.
    pub fn attached(webview: &ICoreWebView2, tab: u64, then: Box<dyn FnOnce(Vec<String>)>) {
        let had = WATCHED.with(|w| w.borrow().get(&tab).map(|w| w.sessions.borrow().clone()));
        if let Some(sessions) = had {
            return then(sessions);
        }
        let sessions = Rc::new(RefCell::new(Vec::<String>::new()));
        let mut receivers = vec![];
        let came = {
            let sessions = sessions.clone();
            // The view comes with the event: a handler that held it would keep it from going.
            DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |webview, args| {
                let (Some(webview), Some(args)) = (webview, args) else {
                    return Ok(());
                };
                let Some(said) = said(&args) else {
                    return Ok(());
                };
                let Some(session) = said["sessionId"].as_str() else {
                    return Ok(());
                };
                if said["targetInfo"]["type"].as_str() != Some("iframe") {
                    return Ok(());
                }
                {
                    let mut sessions = sessions.borrow_mut();
                    if !sessions.iter().any(|s| s == session) {
                        sessions.push(session.to_string());
                    }
                }
                // A frame it keeps in yet another process is attached to through it.
                auto_attach(&webview, Some(session), Box::new(|| {}));
                Ok(())
            }))
        };
        let went = {
            let sessions = sessions.clone();
            DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_, args| {
                if let Some(said) = args.as_ref().and_then(said)
                    && let Some(session) = said["sessionId"].as_str()
                {
                    sessions.borrow_mut().retain(|s| s != session);
                }
                Ok(())
            }))
        };
        for (event, handler) in [
            ("Target.attachedToTarget", came),
            ("Target.detachedFromTarget", went),
        ] {
            let mut token = 0i64;
            // SAFETY: COM calls on the view's own thread.
            unsafe {
                if let Ok(receiver) =
                    webview.GetDevToolsProtocolEventReceiver(&HSTRING::from(event))
                    && receiver
                        .add_DevToolsProtocolEventReceived(&handler, &mut token)
                        .is_ok()
                {
                    receivers.push(receiver);
                }
            }
        }
        WATCHED.with(|w| {
            w.borrow_mut().insert(
                tab,
                Watched {
                    sessions: sessions.clone(),
                    _receivers: receivers,
                },
            )
        });
        auto_attach(
            webview,
            None,
            Box::new(move || then(sessions.borrow().clone())),
        );
    }

    /// Ask the protocol to attach to the frames kept in other processes under `session` (none:
    /// the page itself), then call `then`, attached or not.
    fn auto_attach(webview: &ICoreWebView2, session: Option<&str>, then: Box<dyn FnOnce()>) {
        let again = webview.clone();
        let under = session.map(str::to_string);
        cdp_in(
            webview,
            session,
            "Target.setAutoAttach",
            ATTACH.into(),
            Box::new(move |said| {
                if said.is_some() {
                    return then();
                }
                cdp_in(
                    &again,
                    under.as_deref(),
                    "Target.setAutoAttach",
                    ATTACH_ALL.into(),
                    Box::new(move |_| then()),
                );
            }),
        );
    }

    /// One DevTools protocol call on `webview`, in `session` (that of a frame kept in another
    /// process) or the page's own: `then` gets its answer, or `None` if it failed.
    pub fn cdp_in(
        webview: &ICoreWebView2,
        session: Option<&str>,
        method: &str,
        params: String,
        then: Box<dyn FnOnce(Option<serde_json::Value>)>,
    ) {
        let Some(session) = session else {
            return isolated::cdp(webview, method, params, then);
        };
        let then = Rc::new(Cell::new(Some(then)));
        let answered = then.clone();
        let handler =
            CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |result, answer| {
                let value = result
                    .ok()
                    .and_then(|()| serde_json::from_str::<serde_json::Value>(&answer).ok());
                if let Some(then) = answered.take() {
                    then(value);
                }
                Ok(())
            }));
        // SAFETY: COM calls on the view's own thread, which the handler is called back on.
        let started = unsafe {
            webview.cast::<ICoreWebView2_11>().and_then(|w| {
                w.CallDevToolsProtocolMethodForSession(
                    &HSTRING::from(session),
                    &HSTRING::from(method),
                    &HSTRING::from(params.as_str()),
                    &handler,
                )
            })
        };
        if started.is_err()
            && let Some(then) = then.take()
        {
            then(None);
        }
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use super::{Handle, TABS};
    use block2::{Block, RcBlock};
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
    use objc2::{DefinedClass as _, MainThreadMarker, MainThreadOnly, define_class, msg_send};
    use objc2_foundation::{NSDictionary, NSError, NSString};
    use objc2_web_kit::{
        WKContentWorld, WKFrameInfo, WKScriptMessage, WKScriptMessageHandlerWithReply,
        WKUserContentController, WKUserScript, WKUserScriptInjectionTime,
    };
    use wry::WebViewExtMacOS as _;

    const JS: &str = include_str!("frames.js");
    const HANDLER: &str = "trekFrames";

    define_class!(
        // SAFETY: NSObject has no subclassing requirements; the ivars are dropped with the object.
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "TrekBrowserFrameHandler"]
        #[ivars = u64]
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
                // Nothing goes back to the page's side.
                done.call((std::ptr::null_mut(), std::ptr::null_mut()));
                // SAFETY: WebKit's own message, on the main thread, for the length of the call.
                let frame = unsafe { message.frameInfo() };
                let key = unsafe { message.body() }
                    .downcast::<NSString>()
                    .map(|s| s.to_string())
                    .unwrap_or_default();
                // Only Trek's own script posts here (the handler is in Trek's world alone), and
                // the key goes into scripts Trek writes: it's what `frames.js` makes, or nothing.
                if key.len() != 32 || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return;
                }
                let tab = *self.ivars();
                let top = unsafe { frame.isMainFrame() };
                let origin = origin_of(&frame);
                TABS.with(|t| {
                    let mut t = t.borrow_mut();
                    let tab = t.entry(tab).or_default();
                    if top {
                        // A new page: the frames of the one before went with it. (The same key
                        // again is that page back from the back/forward cache, frames and all.)
                        if tab.top != key {
                            tab.top = key;
                            tab.frames.clear();
                            tab.acted = None;
                        }
                        return;
                    }
                    tab.note(key.clone(), origin, Handle { key, info: frame });
                });
            }
        }
    );

    /// `frame`'s origin, as WebKit has it (`https://id.example`), or nothing for a frame with an
    /// origin all its own, which names no site.
    pub fn origin_of(frame: &WKFrameInfo) -> String {
        // SAFETY: WebKit's own object, on the main thread.
        let origin = unsafe { frame.securityOrigin() };
        let (scheme, host) = unsafe { (origin.protocol().to_string(), origin.host().to_string()) };
        if scheme.is_empty() || host.is_empty() {
            return String::new();
        }
        let port = u16::try_from(unsafe { origin.port() }).unwrap_or(0);
        super::sited(trek_passkeys::Origin::new(&scheme, &host, port).serialize())
    }

    /// Have view `wv` (tab `tab`) say which frames its pages have, before it loads its first.
    pub fn install(wv: &wry::WebView, tab: u64) {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let handler: Retained<Handler> = {
            let this = mtm.alloc::<Handler>().set_ivars(tab);
            // SAFETY: NSObject's own initialiser.
            unsafe { msg_send![super(this), init] }
        };
        // SAFETY: on the main thread, with a live view; the controller keeps the handler.
        unsafe {
            let controller = wv.webview().configuration().userContentController();
            let world = super::isolated::world(mtm);
            let name = NSString::from_str(HANDLER);
            controller.removeScriptMessageHandlerForName_contentWorld(&name, &world);
            controller.addScriptMessageHandlerWithReply_contentWorld_name(
                ProtocolObject::from_ref(&*handler),
                &world,
                &name,
            );
            controller.addUserScript(
                &WKUserScript::initWithSource_injectionTime_forMainFrameOnly_inContentWorld(
                    WKUserScript::alloc(mtm),
                    &NSString::from_str(JS),
                    WKUserScriptInjectionTime::AtDocumentStart,
                    false,
                    &world,
                ),
            );
        }
    }

    /// Run `script` (with `args` as its named arguments) in `world` of `frame`, in the page `wv`
    /// shows; its answer as text ("" when there was none, as for a frame that has gone). For
    /// `passwords.rs`, which fills a sign-in in a frame from Trek's passwords world there.
    pub fn in_passwords_world(
        wv: &wry::WebView,
        frame: &super::Frame,
        world: &WKContentWorld,
        script: &str,
        args: &[(&str, &str)],
    ) -> async_channel::Receiver<String> {
        let (tx, rx) = async_channel::bounded(1);
        let done = RcBlock::new(move |value: *mut AnyObject, _error: *mut NSError| {
            // SAFETY: WebKit hands the script's value (a string, here) or nil, valid for the call.
            let answer = unsafe { value.as_ref() }
                .and_then(|v| v.downcast_ref::<NSString>())
                .map(|s| s.to_string())
                .unwrap_or_default();
            let _ = tx.try_send(answer);
        });
        let keys: Vec<Retained<NSString>> =
            args.iter().map(|(k, _)| NSString::from_str(k)).collect();
        let values: Vec<Retained<NSString>> =
            args.iter().map(|(_, v)| NSString::from_str(v)).collect();
        let key_refs: Vec<&NSString> = keys.iter().map(|k| &**k).collect();
        let value_refs: Vec<&AnyObject> = values.iter().map(|v| -> &AnyObject { v }).collect();
        let args = NSDictionary::<NSString, AnyObject>::from_slices(&key_refs, &value_refs);
        // SAFETY: on the main thread (the handler that gave the frame runs there), with a live
        // view; WebKit copies the block.
        unsafe {
            wv.webview()
                .callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
                    &NSString::from_str(script),
                    Some(&args),
                    Some(&frame.handle.info),
                    world,
                    Some(&done),
                );
        }
        rx
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(any(target_os = "macos", windows)))]
    fn handle() -> Handle {
        Handle
    }

    #[cfg(windows)]
    fn handle() -> Handle {
        Handle {
            id: "F".into(),
            session: None,
        }
    }

    /// A frame another process holds is run in through that process's session, though the
    /// page's own process may name it too.
    #[cfg(windows)]
    #[test]
    fn a_frame_in_another_process_is_that_processs() {
        let at = |id: &str, session: Option<&str>| {
            (
                format!("{id} L"),
                String::new(),
                Handle {
                    id: id.into(),
                    session: session.map(str::to_string),
                },
            )
        };
        let found = held_once(vec![at("A", None), at("B", None), at("B", Some("S1"))]);
        let said: Vec<_> = found
            .iter()
            .map(|(_, _, h)| (h.id.as_str(), h.session.as_deref()))
            .collect();
        assert_eq!(said, [("A", None), ("B", Some("S1"))]);
    }

    /// A frame keeps its number while its document is, and a new document gets a new one: a ref
    /// from the page that was there names nothing in the page that came.
    #[cfg(not(target_os = "macos"))]
    #[test]
    fn a_frames_number_is_its_documents() {
        let mut tab = TabFrames::default();
        tab.note("a 1".into(), "https://a.example".into(), handle());
        tab.note("b 1".into(), "https://b.example".into(), handle());
        tab.note("a 1".into(), "https://a.example".into(), handle());
        assert_eq!(
            tab.frames.iter().map(|(_, f)| f.n).collect::<Vec<_>>(),
            [1, 2]
        );
        tab.note("a 2".into(), "https://a.example".into(), handle());
        assert_eq!(tab.frames.last().unwrap().1.n, 3);
        for i in 0..KEPT + 5 {
            tab.note(format!("x {i}"), String::new(), handle());
        }
        assert_eq!(tab.frames.len(), KEPT);
    }

    /// The protocol's frame tree: every frame under the page's own, at any depth, named by its
    /// frame and its document.
    #[test]
    fn the_frame_tree_lists_the_frames_under_the_page() {
        let tree = serde_json::json!({
            "frame": { "id": "TOP", "loaderId": "L0", "securityOrigin": "https://shop.example" },
            "childFrames": [
                { "frame": { "id": "A", "loaderId": "L1", "securityOrigin": "https://pay.example" },
                  "childFrames": [
                    { "frame": { "id": "B", "loaderId": "L2", "securityOrigin": "https://bank.example" } }
                  ] },
                { "frame": { "id": "C", "loaderId": "L3", "securityOrigin": "https://shop.example" } }
            ]
        });
        let mut found = vec![];
        listed(&tree, true, &mut found);
        assert_eq!(
            found,
            [
                (
                    "A L1".to_string(),
                    "https://pay.example".to_string(),
                    "A".to_string()
                ),
                (
                    "B L2".to_string(),
                    "https://bank.example".to_string(),
                    "B".to_string()
                ),
                (
                    "C L3".to_string(),
                    "https://shop.example".to_string(),
                    "C".to_string()
                ),
            ]
        );
    }
}
