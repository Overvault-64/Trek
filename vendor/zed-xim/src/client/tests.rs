//! Trek: what an input method's messages do, read from octets as an X server brings them.

use super::*;
use alloc::string::ToString;
use xim_parser::{ErrorCode, ErrorFlag};

/// `한글` as libX11 writes it for a Korean input method, the text of the crash this is about.
const HANGUL: &[u8] = b"\x1b$(C\x47\x51\x31\x5b";

#[derive(Default)]
struct Connection {
    sent: Vec<&'static str>,
    attributes: AHashMap<AttributeName, u16>,
}

impl ClientCore for Connection {
    type XEvent = xim_parser::XEvent;

    fn set_attrs(&mut self, _: Vec<Attr>, _: Vec<Attr>) {}
    fn ic_attributes(&self) -> &AHashMap<AttributeName, u16> {
        &self.attributes
    }
    fn im_attributes(&self) -> &AHashMap<AttributeName, u16> {
        &self.attributes
    }
    fn serialize_event(&self, xev: &Self::XEvent) -> xim_parser::XEvent {
        xev.clone()
    }
    fn deserialize_event(&self, xev: &xim_parser::XEvent) -> Self::XEvent {
        xev.clone()
    }
    fn send_req(&mut self, req: Request) -> Result<(), ClientError> {
        self.sent.push(req.name());
        Ok(())
    }
}

#[derive(Default)]
struct App {
    committed: Vec<String>,
    composed: Vec<String>,
    refuses: bool,
}

impl ClientHandler<Connection> for App {
    fn handle_commit(
        &mut self,
        _: &mut Connection,
        _: u16,
        _: u16,
        text: &str,
    ) -> Result<(), ClientError> {
        self.committed.push(text.to_string());
        if self.refuses {
            return Err(ClientError::InvalidReply);
        }
        Ok(())
    }

    fn handle_preedit_draw(
        &mut self,
        _: &mut Connection,
        _: u16,
        _: u16,
        _: i32,
        _: i32,
        _: i32,
        _: PreeditDrawStatus,
        text: &str,
        _: Vec<Feedback>,
    ) -> Result<(), ClientError> {
        self.composed.push(text.to_string());
        Ok(())
    }
}

/// Takes a message the way the connection does: out of octets.
fn take(connection: &mut Connection, app: &mut App, octets: &[u8]) -> Result<(), ClientError> {
    handle_request(connection, app, xim_parser::read(octets)?)
}

fn commit(data: CommitData) -> Vec<u8> {
    xim_parser::write_to_vec(Request::Commit {
        input_method_id: 1,
        input_context_id: 2,
        data,
    })
}

fn chars(octets: &[u8], syncronous: bool) -> Vec<u8> {
    commit(CommitData::Chars {
        commited: octets.to_vec(),
        syncronous,
    })
}

#[test]
fn text_is_committed_and_answered() {
    let (mut connection, mut app) = Default::default();
    take(&mut connection, &mut app, &chars(HANGUL, true)).unwrap();
    assert_eq!(app.committed, ["한글"]);
    assert_eq!(connection.sent, ["SyncReply"]);

    take(
        &mut connection,
        &mut app,
        &chars(b"\x1b%Gcaf\xc3\xa9", false),
    )
    .unwrap();
    assert_eq!(app.committed, ["한글", "café"]);
    assert_eq!(connection.sent, ["SyncReply"], "no reply was asked for");
}

/// The crash: what can't be read is left out, the server has its answer and the next key works.
#[test]
fn text_that_cannot_be_read_ends_nothing() {
    let (mut connection, mut app) = Default::default();
    let unreadable: [&[u8]; 5] = [
        b"\x1b$(Z\x47\x51",
        b"\x1b%Gab\xf0\x9f",
        b"\x1b",
        b"\xff\xff",
        b"\x1b%/2\xff\xffname",
    ];
    for octets in unreadable {
        take(&mut connection, &mut app, &chars(octets, true)).unwrap();
    }
    assert_eq!(connection.sent, ["SyncReply"; 5]);
    assert!(
        app.committed.iter().all(|text| !text.is_empty()),
        "an empty commit types over a selection"
    );

    app.committed.clear();
    take(&mut connection, &mut app, &chars(HANGUL, true)).unwrap();
    assert_eq!(app.committed, ["한글"]);
}

#[test]
fn a_server_is_answered_when_the_app_refuses() {
    let mut connection = Connection::default();
    let mut app = App {
        refuses: true,
        ..Default::default()
    };
    assert!(take(&mut connection, &mut app, &chars(b"a", true)).is_err());
    assert_eq!(connection.sent, ["SyncReply"]);
}

#[test]
fn keys_are_committed_as_their_text() {
    let (mut connection, mut app) = Default::default();
    let eacute = 0xe9;
    let hangul_ga = 0x0100_ac00;
    let enter = 0xff0d;
    for (keysym, syncronous) in [(eacute, false), (hangul_ga, true), (enter, true), (0, true)] {
        let octets = commit(CommitData::Keysym { keysym, syncronous });
        take(&mut connection, &mut app, &octets).unwrap();
    }
    assert_eq!(app.committed, ["é", "가"]);
    assert_eq!(connection.sent, ["SyncReply"; 3]);

    // Both: the text says more than the key it came from, which counts when there's no text.
    for commited in [HANGUL.to_vec(), vec![]] {
        let octets = commit(CommitData::Both {
            keysym: eacute,
            commited,
            syncronous: true,
        });
        take(&mut connection, &mut app, &octets).unwrap();
    }
    assert_eq!(app.committed, ["é", "가", "한글", "é"]);
}

#[test]
fn text_being_composed_is_shown_as_far_as_it_can_be_read() {
    let (mut connection, mut app) = Default::default();
    for octets in [HANGUL, b"ab\x1b$(Z\x47\x51\x1b(Bcd", b""] {
        let draw = xim_parser::write_to_vec(Request::PreeditDraw {
            input_method_id: 1,
            input_context_id: 2,
            caret: 0,
            chg_first: 0,
            chg_length: 0,
            status: PreeditDrawStatus::empty(),
            preedit_string: octets.to_vec(),
            feedbacks: vec![],
        });
        take(&mut connection, &mut app, &draw).unwrap();
    }
    // An empty one clears what's shown, so it does get through.
    assert_eq!(app.composed, ["한글", "abcd", ""]);

    let reset = xim_parser::write_to_vec(Request::ResetIcReply {
        input_method_id: 1,
        input_context_id: 2,
        preedit_string: b"\x1b$(Z\xff".to_vec(),
    });
    take(&mut connection, &mut app, &reset).unwrap();
}

/// Errors are logged, and logs go into crash reports.
#[test]
fn errors_keep_the_servers_words_to_themselves() {
    let (mut connection, mut app) = Default::default();
    let error = xim_parser::write_to_vec(Request::Error {
        input_method_id: 1,
        input_context_id: 2,
        flag: ErrorFlag::INPUT_METHOD_ID_VALID,
        code: ErrorCode::BadSomething,
        detail: "typed".into(),
    });
    let error = take(&mut connection, &mut app, &error).unwrap_err();
    assert!(!error.to_string().contains("typed"), "{}", error);
}

/// Any message at all, whole or broken: a commit, a composition, or noise.
#[test]
fn no_message_ends_the_app() {
    let mut random = 0x2545_f491_4f6c_dd1d_u64;
    let mut next = move || {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        random as usize
    };
    let (mut connection, mut app) = Default::default();
    for _ in 0..100_000 {
        let text: Vec<u8> = (0..next() % 24).map(|_| next() as u8).collect();
        let mut octets = match next() % 3 {
            0 => chars(&text, next() % 2 == 0),
            1 => commit(CommitData::Both {
                keysym: next() as u32,
                commited: text,
                syncronous: true,
            }),
            _ => text,
        };
        if next() % 4 == 0 && !octets.is_empty() {
            let at = next() % octets.len();
            octets[at] = next() as u8;
            octets.truncate(next() % (octets.len() + 1));
        }
        let _ = take(&mut connection, &mut app, &octets);
    }
    app.committed.clear();
    take(&mut connection, &mut app, &chars(HANGUL, false)).unwrap();
    assert_eq!(app.committed, ["한글"]);
}
