//! Shop, the workspace's part (`trek_core::payments::shop`): sessions get `trek-mcp remote
//! trek-shop`, whose `tools/list` and `tools/call` come here over Trek's local channel. Trek asks
//! Shop itself; agents search, ask and put together a checkout, with nothing of the user's in it.
//!
//! `checkout_handoff` is the one step that reaches the user: Trek reads the checkout from Shop
//! again and shows it on the thread's card, asked every time at every access level. **Open
//! checkout** opens the shop's page in Trek's Browser, in a tab no agent can read or act in
//! (`panels::browser::checkout`), where the user pays. Trek never learns whether they did.

use super::Workspace;
use crate::ipc::{Call, Reply};
use gpui_kit::Context;
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use trek_agents::{Decision, McpServer};
use trek_core::payments::AuditPurchase;
use trek_core::payments::shop::{self, Checkout, Class};
use trek_core::secrets::audit;

/// A checkout's card: asked every time, never for the session.
pub(super) const PREFIX: &str = "trek-browser-ask-each-time-no-session-shop-";

/// Whether approval `request_id` is a checkout to open.
pub fn is_card(request_id: &str) -> bool {
    request_id.starts_with(PREFIX)
}

const STOPPED: &str = "The turn was stopped, so Trek didn't open the checkout. Nothing was bought.";
/// How long the Browser has to open the page.
const OPEN_WAIT: Duration = Duration::from_secs(20);
/// How long the card waits for the user.
const ASK_WAIT: Duration = Duration::from_secs(15 * 60);
/// How long an agent may wait on one call: the card, mostly.
const TOOL_TIMEOUT_SECS: u64 = 20 * 60;

/// The address a checkout opens at. It has a key in it: it goes to the Browser and nowhere else,
/// so nothing prints it.
#[derive(Clone)]
pub struct Page {
    address: String,
    opened: async_channel::Sender<()>,
}

impl Page {
    pub(crate) fn address(&self) -> &str {
        &self.address
    }

    /// Where the Browser says its tab is there. Every copy dropped without a word: it isn't.
    pub fn opened(&self) -> async_channel::Sender<()> {
        self.opened.clone()
    }
}

impl std::fmt::Debug for Page {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Page(…)")
    }
}

/// The session's server: `trek-mcp remote trek-shop`, with the session's channel alone.
pub(super) fn server(trek_mcp: &str, env: Vec<(String, String)>) -> McpServer {
    McpServer {
        tool_timeout_secs: Some(TOOL_TIMEOUT_SECS),
        ..McpServer::stdio(
            shop::SERVER,
            trek_mcp,
            vec!["remote".into(), shop::SERVER.to_string()],
            env,
        )
    }
}

fn text(s: impl Into<String>) -> Value {
    json!({ "content": [{ "type": "text", "text": s.into() }] })
}

impl Workspace {
    /// Whether sessions get Shop.
    pub(super) fn shop_tools(&self) -> bool {
        self.settings.payments.shop
    }

    /// An agent's request to Trek's Shop tools (`trek_ipc::remote`, server [`shop::SERVER`]).
    pub(super) fn shop_call(&mut self, call: Call, cx: &mut Context<Self>) {
        let reply = call.reply.clone();
        let fail = |e: String| {
            let _ = call.reply.try_send(Reply::Done(Err(e)));
        };
        if !self.shop_tools() {
            return fail("Shop is off in Trek (Settings › Connections).".into());
        }
        if call.method == trek_ipc::remote::TOOLS {
            let _ = reply.try_send(Reply::Done(Ok(shop::tools())));
            return;
        }
        if self.thread(&call.thread).is_none() {
            return fail("This thread isn't in Trek any more.".into());
        }
        let tool = call.params["name"].as_str().unwrap_or_default().to_string();
        let args = call
            .params
            .get("arguments")
            .cloned()
            .unwrap_or_else(|| json!({}));
        match shop::classify(&tool) {
            Class::Unknown => fail(format!("Trek's Shop has no tool {tool}.")),
            Class::Handoff => self.shop_handoff(call, args, cx),
            Class::Read | Class::Build => {
                let request = match shop::request(&call.thread, &tool, &args) {
                    Ok(r) => r,
                    Err(e) => return fail(e),
                };
                let thread = call.thread.clone();
                trek_core::runtime().spawn(async move {
                    let said = shop::call(&thread, request).await.map(text);
                    let _ = reply.try_send(Reply::Done(said));
                });
            }
        }
    }

    /// `checkout_handoff`: the checkout as Shop has it, on a card; after the user's yes, its page
    /// in the Browser.
    fn shop_handoff(&mut self, call: Call, args: Value, cx: &mut Context<Self>) {
        let reply = call.reply.clone();
        let name = args["checkout"].as_str().unwrap_or_default().to_string();
        let why = args["why"].as_str().unwrap_or_default().trim().to_string();
        if why.is_empty() {
            let _ = reply.try_send(Reply::Done(Err(
                "why is required: say what it's for, so the user can decide.".into(),
            )));
            return;
        }
        let thread = call.thread.clone();
        // The turn it's for: one the user stopped shows no card and opens nothing.
        let turn = |ws: &Workspace, thread: &str| ws.live.get(thread).and_then(|l| l.turn_started);
        let asked_in = turn(self, &thread);
        // From before Trek reads it: what the user is shown is what opens.
        let hold = match shop::hold(&thread, &name) {
            Ok(h) => h,
            Err(e) => {
                let _ = reply.try_send(Reply::Done(Err(e)));
                return;
            }
        };
        let read = {
            let (of, name) = (thread.clone(), name.clone());
            move || {
                let (tx, rx) = async_channel::bounded(1);
                let (of, name) = (of.clone(), name.clone());
                trek_core::runtime().spawn(async move {
                    let _ = tx.try_send(shop::checkout(&of, &name).await);
                });
                async move {
                    rx.recv()
                        .await
                        .unwrap_or_else(|_| Err("Trek stopped before it was done.".into()))
                }
            }
        };
        cx.spawn(async move |this, cx| {
            let checkout = match read().await {
                Ok(c) => c,
                Err(e) => {
                    let _ = reply.try_send(Reply::Done(Err(e)));
                    return;
                }
            };
            let (title, detail) = checkout.card(&why);
            let card = this.update(cx, |ws, cx| {
                (turn(ws, &thread) == asked_in)
                    .then(|| ws.browser_ask_as(PREFIX, &thread, title, detail, cx))
            });
            let Ok(Some((request, answer))) = card else {
                let _ = reply.try_send(Reply::Done(Err(STOPPED.into())));
                return;
            };
            let started = Instant::now();
            let decision = loop {
                match answer.try_recv() {
                    Ok(d) => break Some(d),
                    Err(async_channel::TryRecvError::Closed) => break Some(Decision::Deny),
                    Err(async_channel::TryRecvError::Empty) => {}
                }
                let pending = this
                    .update(cx, |ws, _| ws.browser_ask_pending(&thread, &request))
                    .unwrap_or(false);
                if !pending || started.elapsed() > ASK_WAIT {
                    let _ = this.update(cx, |ws, cx| ws.browser_withdraw(&thread, &request, cx));
                    break None;
                }
                cx.background_executor()
                    .timer(Duration::from_millis(200))
                    .await;
            };
            let yes = matches!(
                decision,
                Some(Decision::Allow | Decision::AllowForSession)
            );
            // The card may have been up a while: the user opens what they said yes to, or nothing.
            let changed = match yes {
                true => match read().await {
                    Ok(now) if now.still(&checkout) => None,
                    Ok(_) => Some("The checkout changed at the shop while the user was asked, so Trek didn't open it. Call checkout_handoff again to show it to them as it is now.".to_string()),
                    Err(e) => Some(format!("Trek couldn't read the checkout again before opening it, so it didn't: {e}")),
                },
                false => None,
            };
            let goes_on = this
                .read_with(cx, |ws, _| turn(ws, &thread) == asked_in)
                .unwrap_or(false);
            let changed = match changed {
                None if yes && !goes_on => Some(STOPPED.to_string()),
                changed => changed,
            };
            // Open once its tab is there, which the Browser says.
            let opened = yes && changed.is_none() && {
                let (opened, there) = async_channel::bounded(1);
                let page = Page {
                    address: checkout.page().to_string(),
                    opened,
                };
                let _ = this.update(cx, |_, cx| {
                    cx.emit(super::WorkspaceEvent::OpenCheckout(page));
                });
                let asked = Instant::now();
                loop {
                    match there.try_recv() {
                        Ok(()) => break true,
                        Err(async_channel::TryRecvError::Closed) => break false,
                        Err(async_channel::TryRecvError::Empty) if asked.elapsed() > OPEN_WAIT => {
                            break false;
                        }
                        Err(async_channel::TryRecvError::Empty) => {}
                    }
                    cx.background_executor()
                        .timer(Duration::from_millis(50))
                        .await;
                }
            };
            let said = this
                .update(cx, |ws, _| {
                    let by = if ws.remote.as_ref().is_some_and(|r| {
                        r.answered
                            .contains_key(&(thread.clone(), request.clone()))
                    }) {
                        "a paired device".to_string()
                    } else {
                        format!("{} (this computer)", crate::remote::computer_name())
                    };
                    if let Some(why) = changed {
                        ws.shop_log(&thread, &checkout, audit::Kind::Failed, &by, &why);
                        return Err(why);
                    }
                    match decision {
                        Some(Decision::Allow | Decision::AllowForSession) if !opened => {
                            let no = "The user said yes, but Trek's Browser didn't open the page. Nothing was bought. Ask them to open Trek's main window, then call checkout_handoff again.";
                            ws.shop_log(&thread, &checkout, audit::Kind::Failed, &by, &why);
                            Err(no.into())
                        }
                        Some(Decision::Allow | Decision::AllowForSession) => {
                            hold.opened();
                            ws.shop_log(&thread, &checkout, audit::Kind::CheckoutOpened, &by, &why);
                            Ok("The user opened the checkout in the Browser and finishes it there themselves. Whether they paid, Trek doesn't know: ask them. The Browser tools wait until they're done.")
                        }
                        Some(Decision::Deny) => {
                            ws.shop_log(&thread, &checkout, audit::Kind::Denied, &by, &why);
                            Err("The user didn't open the checkout. Don't try another way to buy it; ask them what they want.".into())
                        }
                        None => {
                            ws.shop_log(&thread, &checkout, audit::Kind::Unanswered, "", &why);
                            Err("Nobody answered the checkout's card. Nothing was bought.".into())
                        }
                    }
                })
                .unwrap_or_else(|_| Err("Trek closed.".to_string()));
            drop(hold);
            let _ = reply.try_send(Reply::Done(said.map(text)));
        })
        .detach();
    }

    /// A line in the connections' Activity: the shop, the amount and what came of it, never the
    /// checkout's address.
    fn shop_log(&self, thread: &str, checkout: &Checkout, kind: audit::Kind, by: &str, why: &str) {
        let t = self.thread(thread);
        let event = audit::Event {
            kind: Some(kind),
            thread: thread.to_string(),
            thread_title: t.map(|t| t.title.clone()).unwrap_or_default(),
            project: t.and_then(|t| t.project_id.clone()).unwrap_or_default(),
            agent: t.map(|t| t.agent.display_name()).unwrap_or_default(),
            machine: crate::remote::computer_name(),
            mode: "checkout".into(),
            by: by.into(),
            detail: why.chars().take(300).collect(),
            purchase: Some(AuditPurchase {
                merchant: checkout.merchant.clone(),
                merchant_url: format!("https://{}", checkout.site()),
                amount: checkout.total().unwrap_or(0),
                currency: checkout.currency.clone(),
                ..Default::default()
            }),
            ..Default::default()
        };
        if let Err(e) = audit::append(event) {
            tracing::warn!("couldn't write the connections audit log: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_checkouts_card_is_asked_every_time() {
        let id = format!("{PREFIX}1");
        assert!(is_card(&id));
        assert!(super::super::browser_use::is_ask(&id));
        assert!(super::super::browser_use::never_for_session(&id));
        assert!(super::super::browser_use::asks_each_time(&id));
        // It isn't a purchase: nothing is paid by it, and no presence check says otherwise.
        assert!(!super::super::purchase::is_card(&id));
    }

    #[test]
    fn a_checkouts_address_isnt_printed() {
        let page = Page {
            address: "https://shop.example/cart/c/1?key=abc".into(),
            opened: async_channel::bounded(1).0,
        };
        assert!(!format!("{page:?}").contains("key"));
    }

    #[test]
    fn the_session_gets_trek_mcp_remote() {
        let s = server("/bin/trek-mcp", vec![]);
        assert_eq!(s.name, "trek-shop");
        assert!(super::super::mcp::is_reserved_server("trek-shop"));
    }
}
