//! Signing in to a connection on the phone itself (feature `phone_sign_in`). The computer starts
//! the sign-in and keeps everything that proves it's the one asking (PKCE's verifier, the client's
//! secret); the phone gets the page's address, opens it in the system's browser sheet, listens at
//! the address the page comes back to (`http://127.0.0.1:<port>/callback`, on the phone), and
//! gives the computer what came. The computer checks it and trades it for the sign-in, which only
//! it keeps.
//!
//! Served to the phone app over its encrypted link alone: not to the web remote, which can't
//! listen on a port, and not over a plain link (`server.rs`).

use serde::{Deserialize, Serialize};

use super::{ConnectionActionRequest, ConnectionsList, Secret};

/// `phone_sign_in`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "step", rename_all = "snake_case")]
pub enum PhoneSignInRequest {
    /// Do `ask`, and give this phone the page of the sign-in that starts with it. Answered once
    /// the page is known, or that there's none (`ask` needed no sign-in, it failed, or its page
    /// opened on the computer: one only the computer can reach).
    Begin { ask: ConnectionActionRequest },
    /// The page's port is taken on this phone: the same sign-in from the start, at another.
    /// Answered as `begin` is.
    AnotherPort { attempt: u64 },
    /// What the page came back with: the callback's query, as it came. Answered when the sign-in
    /// is over, either way. Refused, with the sign-in going on, when its `state` is another's.
    Finish { attempt: u64, answer: Secret },
    /// The page was closed. Where there's another client to sign in as, it's kept as one that
    /// failed, to start over as that (`other_client`): the page may have said no to this one.
    Cancel { attempt: u64 },
}

impl PhoneSignInRequest {
    /// Whether `ask` can lead to a sign-in: what `begin` takes.
    pub fn may_sign_in(ask: &ConnectionActionRequest) -> bool {
        use ConnectionActionRequest as A;
        match ask {
            A::Add { .. }
            | A::SignIn { .. }
            | A::SetClient { .. }
            | A::AddAccount { .. }
            | A::RetryAccount { .. }
            | A::OtherClient { .. }
            | A::AccountSignIn { .. } => true,
            A::SetOn { on, .. } | A::AppOn { on, .. } => *on,
            A::Remove { .. }
            | A::CancelSignIn { .. }
            | A::SignOut { .. }
            | A::Check { .. }
            | A::SetValues { .. }
            | A::CancelAccount { .. }
            | A::AccountOn { .. }
            | A::CheckAccount { .. }
            | A::RemoveAccount { .. } => false,
        }
    }
}

/// The page a phone opens for a sign-in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhoneSignInPage {
    /// This try at it, for the steps that follow.
    pub attempt: u64,
    /// What to open, https. The sign-in's `state` is in it, so no log has it.
    pub url: Secret,
    /// Where it comes back to: a port of the phone's own.
    pub redirect: String,
}

/// The reply to `phone_sign_in`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhoneSignIn {
    /// The connections as they are after it.
    pub connections: ConnectionsList,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<PhoneSignInPage>,
    /// Why it didn't go through, in the computer's words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{ClientEnvelope, ClientMessage, ServerEnvelope, ServerMessage};

    /// As the phone writes them, and with nothing of the sign-in in what a log line would print.
    #[test]
    fn the_steps_parse_as_the_phone_sends_them_and_print_nothing_secret() {
        for text in [
            r#"{"type":"phone_sign_in","id":"1","step":"begin","ask":{"action":"add_account","group":"google"}}"#,
            r#"{"type":"phone_sign_in","step":"begin","ask":{"action":"sign_in","name":"linear"}}"#,
            r#"{"type":"phone_sign_in","step":"another_port","attempt":7}"#,
            r#"{"type":"phone_sign_in","step":"finish","attempt":7,"answer":"code=brought-back&state=s"}"#,
            r#"{"type":"phone_sign_in","step":"cancel","attempt":7}"#,
        ] {
            let env: ClientEnvelope = serde_json::from_str(text).expect(text);
            assert!(matches!(env.msg, ClientMessage::PhoneSignIn(_)), "{text}");
            assert!(!format!("{env:?}").contains("brought-back"));
        }
        let reply = ServerEnvelope::reply(
            None,
            ServerMessage::PhoneSignIn(PhoneSignIn {
                connections: ConnectionsList::default(),
                page: Some(PhoneSignInPage {
                    attempt: 7,
                    url: Secret::new("https://auth.example.com/?state=only-here"),
                    redirect: "http://127.0.0.1:50123/callback".into(),
                }),
                why: None,
            }),
        );
        assert!(!format!("{reply:?}").contains("only-here"));
        let json = serde_json::to_value(&reply).unwrap();
        assert_eq!(json["type"], "phone_sign_in");
        assert_eq!(
            json["page"]["url"],
            "https://auth.example.com/?state=only-here"
        );
        assert!(json.get("why").is_none());
    }

    #[test]
    fn only_what_can_sign_in_begins_one() {
        use ConnectionActionRequest as A;
        let name = || "gmail".to_string();
        let may = PhoneSignInRequest::may_sign_in;
        assert!(may(&A::SignIn { name: name() }));
        assert!(may(&A::AppOn {
            name: name(),
            entry_id: "googledrive".into(),
            on: true
        }));
        assert!(!may(&A::AppOn {
            name: name(),
            entry_id: "googledrive".into(),
            on: false
        }));
        assert!(!may(&A::Remove { name: name() }));
        assert!(!may(&A::RemoveAccount { name: name() }));
    }
}
