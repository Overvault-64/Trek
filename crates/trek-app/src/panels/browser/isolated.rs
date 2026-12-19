//! Running Trek's own script in a page where the page can't reach it: a script world of Trek's
//! own, which shares the page's document and nothing else. What the page puts on `window`, and
//! what it does to `JSON`, `Element.prototype` and the rest, stays in the page's world; Trek's
//! objects stay in Trek's. Browser use runs there (`agent.rs`), because what its script reports
//! decides whether the user is asked before an agent types a password or sends a form away.
//!
//! - macOS: a `WKContentWorld` of Trek's own (`evaluateJavaScript:inFrame:inContentWorld:`).
//! - Linux: a WebKitGTK script world, by name (`webkit_web_view_evaluate_javascript`).
//! - Windows: WebView2's `ExecuteScript` only knows the page's world, so the world is made over
//!   the DevTools protocol (`Page.createIsolatedWorld`, the world content scripts get) and the
//!   script run in it (`Runtime.evaluate`). Should the protocol refuse (it shouldn't, and a page
//!   can't make it), the script runs in the page's world after all, written for that case: it
//!   uses nothing it finds on `window` (`agent.js`, not `isolated`). The page's own `JSON` and
//!   DOM prototypes are then the ones it calls, so the probe can't be trusted there: the
//!   fallback marks the tab it runs in as it falls back (`Untrusted`), and every click, type
//!   and press in it asks the user (`agent.rs`).

use std::cell::Cell;
use std::rc::Rc;

/// The world's name: one for every page, kept for the life of each document.
pub(super) const WORLD: &str = "trek-agent";

/// Set once a script ran in the page's own world after all (Windows' fallback), so what it said
/// is the page's word, not Trek's. The fallback sets it itself, as it falls back and before
/// that script runs: it holds whether or not anyone still waits for the script's answer, and
/// whichever tab is in front by then. A clone is the same mark. Each tab has its own
/// (`Tab::untrusted_probe`), and so does each run of the element picker.
#[derive(Clone, Debug, Default)]
pub struct Untrusted(Rc<Cell<bool>>);

impl Untrusted {
    /// Only where a script can fall back to the page's world (or a test makes it).
    #[cfg(any(test, not(any(target_os = "macos", target_os = "linux"))))]
    pub fn set(&self) {
        self.0.set(true);
    }

    pub fn get(&self) -> bool {
        self.0.get()
    }
}

// WebKit keeps a world by name only while something holds it: one made by name for a single
// evaluation goes with it, and the next evaluation by that name gets a new world with nothing of
// the last one's in it. So Trek holds its world for as long as it runs, and what a script leaves
// on the world's global (the agent's commands, what the element picker was given) is there for the
// next one. WebView2's DevTools worlds are kept by name by the engine itself.
#[cfg(target_os = "macos")]
thread_local! {
    static KEPT: std::cell::OnceCell<objc2::rc::Retained<objc2_web_kit::WKContentWorld>> =
        const { std::cell::OnceCell::new() };
}
#[cfg(target_os = "linux")]
thread_local! {
    static KEPT: std::cell::OnceCell<webkit2gtk::UserScript> = const { std::cell::OnceCell::new() };
}

/// What `done` is handed: the script's value as text (JSON, or JSON of a JSON string as wry's own
/// evaluation gives it; `agent_core::answer` reads both), or nothing for a script that didn't
/// run.
pub type Done = Box<dyn FnOnce(String)>;

/// Run `isolated` in Trek's world of the page `wv` shows, and hand `done` its value. `page` is
/// the same script written for the page's own world, for a platform that can't have one of
/// Trek's (see the module's notes).
#[cfg(target_os = "macos")]
pub fn eval(
    wv: &wry::WebView,
    isolated: &str,
    _page: &str,
    _untrusted: Option<Untrusted>,
    done: Done,
) -> Result<(), String> {
    eval_in(wv, None, isolated, done)
}

/// Trek's world, held for as long as Trek runs (see `KEPT`).
#[cfg(target_os = "macos")]
pub(super) fn world(
    mtm: objc2::MainThreadMarker,
) -> objc2::rc::Retained<objc2_web_kit::WKContentWorld> {
    use objc2_foundation::NSString;
    use objc2_web_kit::WKContentWorld;
    // SAFETY: on the main thread, which `mtm` says this is.
    KEPT.with(|kept| {
        kept.get_or_init(|| unsafe {
            WKContentWorld::worldWithName(&NSString::from_str(WORLD), mtm)
        })
        .clone()
    })
}

/// `eval`, in `frame` of the page (`frames.rs`), or in the page's own frame (none). A frame that
/// has gone hands `done` nothing.
#[cfg(target_os = "macos")]
pub(super) fn eval_in(
    wv: &wry::WebView,
    frame: Option<&objc2_web_kit::WKFrameInfo>,
    isolated: &str,
    done: Done,
) -> Result<(), String> {
    use block2::RcBlock;
    use objc2::MainThreadMarker;
    use objc2::runtime::AnyObject;
    use objc2_foundation::{NSError, NSString};
    use wry::WebViewExtMacOS as _;
    let mtm = MainThreadMarker::new().ok_or("The page can't run scripts off the main thread.")?;
    let view = wv.webview();
    let done = std::cell::Cell::new(Some(done));
    let handler = RcBlock::new(move |value: *mut AnyObject, _: *mut NSError| {
        // SAFETY: WebKit hands the script's value (a string, here) or nil, valid for the call.
        let text = unsafe { value.as_ref() }
            .and_then(|v| v.downcast_ref::<NSString>())
            .map(|s| s.to_string())
            .unwrap_or_default();
        if let Some(done) = done.take() {
            done(text);
        }
    });
    let world = world(mtm);
    // SAFETY: on the main thread, with a live view; WebKit copies the block.
    unsafe {
        view.evaluateJavaScript_inFrame_inContentWorld_completionHandler(
            &NSString::from_str(isolated),
            frame,
            &world,
            Some(&handler),
        );
    }
    Ok(())
}

#[cfg(target_os = "linux")]
pub fn eval(
    wv: &wry::WebView,
    isolated: &str,
    _page: &str,
    _untrusted: Option<Untrusted>,
    done: Done,
) -> Result<(), String> {
    use javascriptcore::ValueExt as _;
    use webkit2gtk::WebViewExt as _;
    use wry::WebViewExtUnix as _;
    // A script made for the world holds it (it's never added to a page).
    KEPT.with(|kept| {
        kept.get_or_init(|| {
            webkit2gtk::UserScript::for_world(
                "",
                webkit2gtk::UserContentInjectedFrames::TopFrame,
                webkit2gtk::UserScriptInjectionTime::End,
                WORLD,
                &[],
                &[],
            )
        });
    });
    wv.webview().evaluate_javascript(
        isolated,
        Some(WORLD),
        None,
        None::<&gtk::gio::Cancellable>,
        move |result| {
            // The script's value is a string (its answer as JSON).
            let text = result
                .ok()
                .filter(|v| v.is_string())
                .map(|v| v.to_str().to_string())
                .unwrap_or_default();
            done(text);
        },
    );
    Ok(())
}

/// What `eval` asks of WebView2 on Windows. Kept apart from it, so the order of the steps, and
/// the moment a fallback is marked, are tested on every platform (`held`).
#[cfg(any(windows, test))]
pub(super) trait Engine: Clone + 'static {
    /// One DevTools protocol call: `then` gets its answer, or `None` if it failed.
    fn cdp(&self, method: &str, params: String, then: Box<dyn FnOnce(Option<serde_json::Value>)>);
    /// Run `script` in the page's own world: `done` gets its value, or nothing if it couldn't.
    fn in_page(&self, script: &str, done: Done);
}

/// Windows' `eval`, on `engine`: Trek's world is made over the DevTools protocol and `isolated`
/// run in it. Should a step fail, `page` runs in the page's own world, and `untrusted` is set
/// right then, before it runs.
#[cfg(any(windows, test))]
pub(super) fn eval_on(
    engine: &impl Engine,
    isolated: &str,
    page: &str,
    untrusted: Option<Untrusted>,
    done: Done,
) {
    use serde_json::json;
    use std::sync::atomic::{AtomicBool, Ordering};

    static SAID: AtomicBool = AtomicBool::new(false);
    let done = Rc::new(Cell::new(Some(done)));
    // The page's own world, when Trek's can't be had: said once, since it isn't expected.
    let in_page = {
        let (engine, done, page) = (engine.clone(), done.clone(), page.to_string());
        Rc::new(move |why: &str| {
            // Marked here, as it falls back, not by whoever waits for the answer: they may have
            // given up by now, and another tab may be in front (`agent.rs`).
            if let Some(u) = &untrusted {
                u.set();
            }
            if !SAID.swap(true, Ordering::Relaxed) {
                tracing::warn!(
                    "browser use: no script world of Trek's own ({why}); its script runs in the page's"
                );
            }
            if let Some(done) = done.take() {
                engine.in_page(&page, done);
            }
        })
    };
    let (for_world, for_run) = (engine.clone(), engine.clone());
    let (no_frame, no_world, no_run) = (in_page.clone(), in_page.clone(), in_page);
    let isolated = isolated.to_string();
    engine.cdp(
        "Page.getFrameTree",
        "{}".into(),
        Box::new(move |tree| {
            let Some(frame) = tree
                .as_ref()
                .and_then(|t| t["frameTree"]["frame"]["id"].as_str())
            else {
                return no_frame("the page's frame isn't known");
            };
            let params = json!({ "frameId": frame, "worldName": WORLD }).to_string();
            for_world.cdp(
                "Page.createIsolatedWorld",
                params,
                Box::new(move |made| {
                    let Some(context) =
                        made.as_ref().and_then(|m| m["executionContextId"].as_i64())
                    else {
                        return no_world("the world wasn't made");
                    };
                    let params = json!({ "expression": isolated, "contextId": context, "returnByValue": true }).to_string();
                    for_run.cdp(
                        "Runtime.evaluate",
                        params,
                        Box::new(move |ran| {
                            let Some(ran) = ran else {
                                return no_run("the script wasn't run");
                            };
                            // A script that threw (or didn't parse) has no answer.
                            let text = if ran["exceptionDetails"].is_object() {
                                String::new()
                            } else {
                                ran["result"]["value"]
                                    .as_str()
                                    .unwrap_or_default()
                                    .to_string()
                            };
                            if let Some(done) = done.take() {
                                done(text);
                            }
                        }),
                    );
                }),
            );
        }),
    );
}

/// The page's view, as `eval_on` asks it.
#[cfg(windows)]
#[derive(Clone)]
struct WebView2(webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2);

#[cfg(windows)]
impl Engine for WebView2 {
    fn cdp(&self, method: &str, params: String, then: Box<dyn FnOnce(Option<serde_json::Value>)>) {
        cdp(&self.0, method, params, then);
    }

    fn in_page(&self, script: &str, done: Done) {
        use webview2_com::ExecuteScriptCompletedHandler;
        use windows_61::core::HSTRING;
        let done = Rc::new(Cell::new(Some(done)));
        let answered = done.clone();
        let handler = ExecuteScriptCompletedHandler::create(Box::new(move |_, value| {
            if let Some(done) = answered.take() {
                done(value);
            }
            Ok(())
        }));
        // SAFETY: a COM call on the view's own thread.
        if unsafe { self.0.ExecuteScript(&HSTRING::from(script), &handler) }.is_err()
            && let Some(done) = done.take()
        {
            done(String::new());
        }
    }
}

#[cfg(windows)]
pub fn eval(
    wv: &wry::WebView,
    isolated: &str,
    page: &str,
    untrusted: Option<Untrusted>,
    done: Done,
) -> Result<(), String> {
    use wry::WebViewExtWindows as _;
    eval_on(&WebView2(wv.webview()), isolated, page, untrusted, done);
    Ok(())
}

/// One DevTools protocol call on `webview`: `then` gets its answer, or `None` if it failed.
#[cfg(windows)]
pub(super) fn cdp(
    webview: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2,
    method: &str,
    params: String,
    then: Box<dyn FnOnce(Option<serde_json::Value>)>,
) {
    use webview2_com::CallDevToolsProtocolMethodCompletedHandler;
    use windows_61::core::HSTRING;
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
    // SAFETY: a COM call on the view's own thread, which the handler is called back on.
    let started = unsafe {
        webview.CallDevToolsProtocolMethod(
            &HSTRING::from(method),
            &HSTRING::from(params.as_str()),
            &handler,
        )
    };
    if started.is_err()
        && let Some(then) = then.take()
    {
        then(None);
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
pub fn eval(
    wv: &wry::WebView,
    _isolated: &str,
    page: &str,
    untrusted: Option<Untrusted>,
    done: Done,
) -> Result<(), String> {
    if let Some(u) = untrusted {
        u.set();
    }
    wv.evaluate_script_with_callback(page, done)
        .map_err(|e| e.to_string())
}

/// A view whose DevTools calls wait until a test answers them, as WebView2's do while the
/// protocol is slow; a script run in the page's own world waits the same way.
#[cfg(test)]
pub(super) mod held {
    use super::{Done, Engine};
    use serde_json::Value;
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::rc::Rc;

    type Call = (String, Value, Box<dyn FnOnce(Option<Value>)>);

    #[derive(Clone, Default)]
    pub struct Held {
        calls: Rc<RefCell<VecDeque<Call>>>,
        pages: Rc<RefCell<VecDeque<(String, Done)>>>,
    }

    impl Held {
        /// Answer the oldest protocol call still waiting, which must be `method`, with `answer`
        /// (`None`: the call failed). What it was asked with.
        pub fn answer(&self, method: &str, answer: Option<Value>) -> Value {
            let (asked, params, then) = self
                .calls
                .borrow_mut()
                .pop_front()
                .unwrap_or_else(|| panic!("no protocol call waits for {method}"));
            assert_eq!(asked, method);
            then(answer);
            params
        }

        /// Answer the oldest script waiting in the page's own world, which must be `script`.
        pub fn page_answers(&self, script: &str, value: &str) {
            let (ran, done) = self
                .pages
                .borrow_mut()
                .pop_front()
                .expect("no script waits in the page's own world");
            assert_eq!(ran, script);
            done(value.to_string());
        }

        /// How many scripts wait in the page's own world.
        pub fn in_page_waiting(&self) -> usize {
            self.pages.borrow().len()
        }
    }

    impl Engine for Held {
        fn cdp(&self, method: &str, params: String, then: Box<dyn FnOnce(Option<Value>)>) {
            let params = serde_json::from_str(&params).expect("the call's parameters are JSON");
            self.calls
                .borrow_mut()
                .push_back((method.to_string(), params, then));
        }

        fn in_page(&self, script: &str, done: Done) {
            self.pages
                .borrow_mut()
                .push_back((script.to_string(), done));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::held::Held;
    use super::{Untrusted, WORLD, eval_on};
    use serde_json::json;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// A run of `eval_on` with a view of its own: its mark, and its answer once it comes.
    fn run() -> (Held, Untrusted, Rc<RefCell<Option<String>>>) {
        let (view, mark) = (Held::default(), Untrusted::default());
        let got: Rc<RefCell<Option<String>>> = Rc::default();
        let answer = Rc::clone(&got);
        eval_on(
            &view,
            "ours()",
            "pages()",
            Some(mark.clone()),
            Box::new(move |s| *answer.borrow_mut() = Some(s)),
        );
        (view, mark, got)
    }

    fn frame_tree() -> serde_json::Value {
        json!({ "frameTree": { "frame": { "id": "F1" } } })
    }

    #[test]
    fn a_script_runs_in_treks_world_where_the_protocol_answers() {
        let (view, mark, got) = run();
        view.answer("Page.getFrameTree", Some(frame_tree()));
        let made = view.answer(
            "Page.createIsolatedWorld",
            Some(json!({ "executionContextId": 7 })),
        );
        assert_eq!(made, json!({ "frameId": "F1", "worldName": WORLD }));
        let ran = view.answer(
            "Runtime.evaluate",
            Some(json!({ "result": { "value": "{\"ok\":true}" } })),
        );
        assert_eq!(
            ran,
            json!({ "expression": "ours()", "contextId": 7, "returnByValue": true })
        );
        assert_eq!(got.borrow().as_deref(), Some("{\"ok\":true}"));
        assert!(!mark.get(), "nothing ran in the page's own world");
        assert_eq!(view.in_page_waiting(), 0);
    }

    #[test]
    fn a_poll_that_fell_back_says_nothing_of_the_next() {
        // The element picker polls one view with a mark each: the answer a poll reads in Trek's
        // world is Trek's, whatever an earlier poll did.
        let view = Held::default();
        let (first, second) = (Untrusted::default(), Untrusted::default());
        eval_on(
            &view,
            "poll()",
            "poll()",
            Some(first.clone()),
            Box::new(|_| {}),
        );
        view.answer("Page.getFrameTree", None);
        view.page_answers("poll()", r#""{\"t\":\"gone\"}""#);
        assert!(first.get());
        let got: Rc<RefCell<Option<String>>> = Rc::default();
        let answer = Rc::clone(&got);
        eval_on(
            &view,
            "poll()",
            "poll()",
            Some(second.clone()),
            Box::new(move |s| *answer.borrow_mut() = Some(s)),
        );
        view.answer("Page.getFrameTree", Some(frame_tree()));
        view.answer(
            "Page.createIsolatedWorld",
            Some(json!({ "executionContextId": 8 })),
        );
        view.answer(
            "Runtime.evaluate",
            Some(json!({ "result": { "value": r#"{"t":"pick"}"# } })),
        );
        assert_eq!(got.borrow().as_deref(), Some(r#"{"t":"pick"}"#));
        assert!(!second.get(), "read in Trek's world");
    }

    #[test]
    fn a_script_that_threw_in_treks_world_has_no_answer() {
        let (view, mark, got) = run();
        view.answer("Page.getFrameTree", Some(frame_tree()));
        view.answer(
            "Page.createIsolatedWorld",
            Some(json!({ "executionContextId": 7 })),
        );
        view.answer(
            "Runtime.evaluate",
            Some(json!({ "exceptionDetails": { "text": "Uncaught" } })),
        );
        assert_eq!(got.borrow().as_deref(), Some(""));
        assert!(!mark.get());
    }

    #[test]
    fn a_fallback_is_marked_before_the_pages_script_runs() {
        // Each step that can fail: the page's frame isn't known, the world isn't made, the
        // script isn't run there.
        let steps = [
            "Page.getFrameTree",
            "Page.createIsolatedWorld",
            "Runtime.evaluate",
        ];
        for (fails, step) in steps.into_iter().enumerate() {
            let (view, mark, got) = run();
            if fails > 0 {
                view.answer("Page.getFrameTree", Some(frame_tree()));
            }
            if fails > 1 {
                view.answer(
                    "Page.createIsolatedWorld",
                    Some(json!({ "executionContextId": 7 })),
                );
            }
            assert!(!mark.get(), "step {fails}: not yet");
            view.answer(step, None);
            assert!(mark.get(), "step {fails}: marked as it falls back");
            assert!(
                got.borrow().is_none(),
                "step {fails}: before the page answers"
            );
            view.page_answers("pages()", "\"{\\\"page\\\":true}\"");
            assert_eq!(
                got.borrow().as_deref(),
                Some("\"{\\\"page\\\":true}\""),
                "step {fails}"
            );
        }
    }
}
