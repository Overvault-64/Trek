//! A connection's sign-in with its page on a phone (`trek_remote::PhoneSignInRequest`): started
//! here as any is (`mcp.rs`, `mcp_accounts.rs`), its page's address handed to the phone that asked
//! instead of to this computer's browser, and what came back there given to the sign-in, which
//! checks it as it checks its own browser's. Here as anywhere the verifier, the client's secret
//! and what's signed in to stay on this computer.

use gpui_kit::Context;
use tokio::sync::oneshot;
use trek_agents::mcp_oauth::{self, Back, PhoneAnswer, SignIn};
use trek_remote as tr;

use super::Workspace;
use super::mcp::{McpSignIn, from_phone, next_sign_in};

/// A sign-in's page, for whichever browser it's opened in.
pub(super) struct SignInPage {
    pub url: String,
    redirect: String,
    port: u16,
    back: Back,
}

impl SignInPage {
    pub fn of(sign_in: &mut SignIn) -> Self {
        Self {
            url: sign_in.url.clone(),
            redirect: sign_in.redirect.clone(),
            port: sign_in.port,
            back: sign_in.back(),
        }
    }
}

/// What a phone has of a sign-in, by the same key as `mcp_sign_ins`. It goes when the sign-in is
/// over, which is what those who wait for `page` and `over` hear.
#[derive(Default)]
pub(super) struct PhoneSide {
    /// The phone waits for the page.
    page: Option<oneshot::Sender<tr::PhoneSignInPage>>,
    /// The sign-in's number, once the phone has its page.
    attempt: Option<u64>,
    /// The port it comes back to, there.
    port: Option<u16>,
    answer: Option<PhoneAnswer>,
    /// The phone gave the answer, and waits for how it went.
    over: Option<oneshot::Sender<()>>,
}

/// What's said of a sign-in whose page was closed on the phone, where it isn't just put away.
const CLOSED: &str = "Its page was closed before you signed in.";

/// What a sign-in that begins leads to, once that's known: what it goes by, none when nothing
/// needed one, or why it couldn't begin.
pub(crate) type Begins = Result<Option<String>, String>;

impl Workspace {
    /// Do `f`, and say what sign-in it started, if any.
    pub(crate) fn sign_in_started_by(
        &mut self,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut Self, &mut Context<Self>),
    ) -> Option<String> {
        let before = next_sign_in();
        f(self, cx);
        (self.mcp_sign_ins.iter())
            .find(|(_, s)| s.id().is_some_and(|id| id > before))
            .map(|(key, _)| key.clone())
    }

    /// Hand `page`, sign-in `id`'s under `key`, to the phone that asked for it. Whether one did
    /// and can open it: else it's for a browser here.
    pub(super) fn hand_to_phone(&mut self, key: &str, id: u64, page: SignInPage) -> bool {
        let Some(side) = self.mcp_phone.get_mut(key) else {
            return false;
        };
        let Some(to) = side.page.take() else {
            return false;
        };
        // A server on this computer has its page here too.
        if !mcp_oauth::opens_on_a_phone(&page.url) {
            self.mcp_phone.remove(key);
            return false;
        }
        side.attempt = Some(id);
        side.port = Some(page.port);
        side.answer = Some(page.back.to_a_phone());
        let _ = to.send(tr::PhoneSignInPage {
            attempt: id,
            url: tr::Secret::new(page.url),
            redirect: page.redirect,
        });
        true
    }

    /// The sign-in `key` is over, or is given up: a phone has no more to do with it.
    pub(super) fn phone_is_done(&mut self, key: &str) {
        from_phone(key, Some(false));
        self.mcp_phone.remove(key);
    }

    fn on_phone(&self, attempt: u64) -> Option<String> {
        (self.mcp_phone.iter())
            .find(|(_, s)| s.attempt == Some(attempt))
            .map(|(key, _)| key.clone())
    }

    /// Make way for a phone's sign-in by `ask`: one a phone has already gives way to it, one open
    /// here (or with a code out) doesn't.
    fn make_way(
        &mut self,
        ask: &tr::ConnectionActionRequest,
        cx: &mut Context<Self>,
    ) -> tr::HostResult<()> {
        use tr::ConnectionActionRequest as A;
        let name = match ask {
            A::SignIn { name }
            | A::SetOn { name, .. }
            | A::AppOn { name, .. }
            | A::AccountSignIn { name } => name.clone(),
            // A new one, or one that starts over by itself.
            _ => return Ok(()),
        };
        let mut keys = self
            .account_of(&name)
            .map_or_else(Vec::new, |(_, a)| a.connections);
        if !keys.contains(&name) {
            keys.push(name);
        }
        for key in keys {
            if !self.mcp_sign_ins.get(&key).is_some_and(McpSignIn::busy) {
                continue;
            }
            if !self.mcp_phone.contains_key(&key) {
                return Err(tr::HostError::conflict(
                    "It's being signed in to already. Cancel that first.",
                ));
            }
            self.cancel_mcp_sign_in(&key, cx);
        }
        Ok(())
    }

    /// A phone signs in to a connection: begin, its answer, another port, or no more.
    pub(crate) fn remote_phone_sign_in(
        &mut self,
        req: tr::PhoneSignInRequest,
        reply: tr::Reply<tr::PhoneSignIn>,
        cx: &mut Context<Self>,
    ) {
        use tr::PhoneSignInRequest as P;
        let over = || tr::HostError::not_found("That sign-in is over. Start it again.");
        match req {
            P::Begin { ask } => {
                if !P::may_sign_in(&ask) {
                    let _ = reply.send(Err(tr::HostError::bad_request(
                        "There's nothing to sign in to there.",
                    )));
                    return;
                }
                if let Err(e) = self.make_way(&ask, cx) {
                    let _ = reply.send(Err(e));
                    return;
                }
                self.start_phone_sign_in(ask, reply, cx);
            }
            P::AnotherPort { attempt } => {
                let Some(key) = self.on_phone(attempt) else {
                    let _ = reply.send(Err(over()));
                    return;
                };
                let taken = self.mcp_phone.get(&key).and_then(|s| s.port);
                self.phone_ports_taken.extend(taken);
                let again = self.sign_in_started_by(cx, |this, cx| {
                    if this.mcp_asks.contains_key(&key) {
                        return this.retry_account_sign_in(&key, None, cx);
                    }
                    this.cancel_mcp_sign_in(&key, cx);
                    this.sign_in_mcp_server(&key, cx);
                });
                self.page_for_phone(Ok(again), reply, cx);
            }
            P::Finish { attempt, answer } => {
                let Some(key) = self.on_phone(attempt) else {
                    let _ = reply.send(Err(over()));
                    return;
                };
                let Some(side) = self.mcp_phone.get_mut(&key) else {
                    return;
                };
                let taken = match side.answer.as_mut() {
                    Some(sign_in) => sign_in.take(answer.expose()),
                    None => Err("That sign-in is over."),
                };
                if let Err(why) = taken {
                    let _ = reply.send(Err(tr::HostError::bad_request(why)));
                    return;
                }
                let (tell, over) = oneshot::channel();
                side.over = Some(tell);
                let task = cx.spawn(async move |this, cx| {
                    // Dropped when the sign-in is over, however it went.
                    let _ = over.await;
                    let _ = this.update(cx, |this, cx| {
                        let _ = reply.send(Ok(this.after_phone_sign_in(Some(&key), cx)));
                    });
                });
                self.keep(task);
            }
            P::Cancel { attempt } => {
                if let Some(key) = self.on_phone(attempt) {
                    self.closed_on_phone(&key, cx);
                }
                let _ = reply.send(Ok(self.after_phone_sign_in(None, cx)));
            }
        }
    }

    /// The phone's page was closed, so the sign-in `key` is given up. One that could go as the
    /// other client stays, as failed, to offer that: a page that turned this one away never comes
    /// back to say so.
    fn closed_on_phone(&mut self, key: &str, cx: &mut Context<Self>) {
        let ask = (self.other_client(key)).and_then(|_| self.mcp_asks.get(key).cloned());
        let Some(ask) = ask else {
            return self.cancel_account_sign_in(key, cx);
        };
        self.cancel_mcp_sign_in(key, cx);
        self.mcp_asks.insert(key.to_string(), ask);
        self.mcp_sign_ins
            .insert(key.to_string(), McpSignIn::Failed(CLOSED.into()));
        cx.notify();
    }

    /// Answer a phone with the page of the sign-in that began for it, once it's known.
    pub(crate) fn page_for_phone(
        &mut self,
        began: Begins,
        reply: tr::Reply<tr::PhoneSignIn>,
        cx: &mut Context<Self>,
    ) {
        let key = match began {
            Ok(Some(key)) => key,
            Ok(None) => {
                let _ = reply.send(Ok(self.after_phone_sign_in(None, cx)));
                return;
            }
            Err(why) => {
                let _ = reply.send(Err(tr::HostError::other(why)));
                return;
            }
        };
        let (to, page) = oneshot::channel();
        // A code to enter is the phone's to show, as it is without this.
        from_phone(&key, Some(true));
        self.mcp_phone.insert(
            key.clone(),
            PhoneSide {
                page: Some(to),
                ..Default::default()
            },
        );
        let task = cx.spawn(async move |this, cx| {
            let page = page.await.ok();
            let _ = this.update(cx, |this, cx| {
                let mut said = this.after_phone_sign_in(Some(&key), cx);
                said.page = page;
                let _ = reply.send(Ok(said));
            });
        });
        self.keep(task);
    }

    /// The sign-in `key` asks for a code instead: the phone finds it with the connections.
    pub(super) fn code_for_phone(&mut self, key: &str) {
        self.mcp_phone.remove(key);
    }

    fn after_phone_sign_in(
        &mut self,
        key: Option<&str>,
        cx: &mut Context<Self>,
    ) -> tr::PhoneSignIn {
        let why = match key.and_then(|k| self.mcp_sign_ins.get(k)) {
            Some(McpSignIn::Failed(why)) => Some(why.clone()),
            _ => None,
        };
        tr::PhoneSignIn {
            connections: self.remote_connections(cx),
            page: None,
            why,
        }
    }
}
