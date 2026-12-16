//! A parser for reading and writing the X Input Method protocol.
//!
//! This is intended to be used as a building block for higher level libraries. See the
//! [`xim`] crate for an example.
//!
//! [`xim`]: https://crates.io/crates/xim

#![allow(clippy::uninlined_format_args, clippy::needless_borrow)]
#![forbid(unsafe_code, future_incompatible)]
#![no_std]

extern crate alloc;

#[cfg(any(test, feature = "std"))]
extern crate std;

use alloc::vec::Vec;

pub mod attrs;
mod parser;

pub use parser::*;

pub fn write_extend_vec(f: impl XimWrite, out: &mut Vec<u8>) {
    let from = out.len();
    out.extend(core::iter::repeat_n(0, f.size()));
    f.write(&mut Writer::new(&mut out[from..]));
}

pub fn write_to_vec(f: impl XimWrite) -> Vec<u8> {
    let mut out: Vec<u8> = core::iter::repeat_n(0, f.size()).collect();
    f.write(&mut Writer::new(&mut out));
    out
}

#[cfg(test)]
mod tests {
    use crate::{parser::*, write_to_vec};
    use alloc::vec;
    use alloc::vec::Vec;

    #[cfg(target_endian = "little")]
    #[test]
    fn read_connect_req() {
        let req: Request = read(b"\x01\x00\x00\x00\x6c\x00\x00\x00\x00\x00\x00\x00").unwrap();

        assert_eq!(
            req,
            Request::Connect {
                endian: Endian::Native,
                client_auth_protocol_names: vec![],
                client_minor_protocol_version: 0,
                client_major_protocol_version: 0,
            }
        );
    }

    #[test]
    fn read_open() {
        let req = read::<Request>(&[
            30, 0, 2, 0, 5, 101, 110, 95, 85, 83, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ])
        .unwrap();
        assert_eq!(
            req,
            Request::Open {
                locale: "en_US".into(),
            }
        );
    }

    #[test]
    fn read_query() {
        let req = read::<Request>(&[
            40, 0, 5, 0, 0, 0, 13, 0, 12, 88, 73, 77, 95, 69, 88, 84, 95, 77, 79, 86, 69, 0, 0, 0,
        ])
        .unwrap();
        assert_eq!(
            req,
            Request::QueryExtension {
                input_method_id: 0,
                extensions: vec!["XIM_EXT_MOVE".into(),],
            }
        );
    }

    #[test]
    fn read_input_styles() {
        let styles: InputStyleList = read(&[1, 0, 0, 0, 4, 1, 0, 0]).unwrap();

        assert_eq!(
            styles,
            InputStyleList {
                styles: vec![InputStyle::PREEDIT_POSITION | InputStyle::STATUS_AREA]
            }
        );
    }

    #[test]
    fn commit() {
        let req = Request::Commit {
            input_method_id: 1,
            input_context_id: 1,
            data: CommitData::Chars {
                commited: b"\x1b$(C\x38\x3f".to_vec(),
                syncronous: false,
            },
        };

        write_to_vec(req);
    }

    /// Trek: what ibus sends for a Korean word, asking for a SyncReply as it always does.
    #[cfg(target_endian = "little")]
    #[test]
    fn read_synchronous_commit() {
        let req = read::<Request>(
            b"\x3f\x00\x05\x00\x01\x00\x02\x00\x03\x00\x08\x00\x1b$(C\x47\x51\x31\x5b\x00\x00\x00\x00",
        )
        .unwrap();
        assert_eq!(
            req,
            Request::Commit {
                input_method_id: 1,
                input_context_id: 2,
                data: CommitData::Chars {
                    commited: b"\x1b$(C\x47\x51\x31\x5b".to_vec(),
                    syncronous: true,
                },
            }
        );
    }

    /// Trek: each kind of commit is read as it was written, with and without the reply asked for.
    #[test]
    fn commits_read_back() {
        for syncronous in [false, true] {
            for data in [
                CommitData::Chars {
                    commited: vec![0xe9, 0x20],
                    syncronous,
                },
                CommitData::Keysym {
                    keysym: 0xe9,
                    syncronous,
                },
                CommitData::Both {
                    keysym: 0xe9,
                    commited: vec![0xe9],
                    syncronous,
                },
            ] {
                let req = Request::Commit {
                    input_method_id: 1,
                    input_context_id: 2,
                    data,
                };
                assert_eq!(read::<Request>(&write_to_vec(&req)).unwrap(), req);
            }
        }
    }

    #[test]
    fn hot_keys_read_back() {
        let keys = HotKeyTriggers {
            triggers: [(1, HotKeyState::On), (2, HotKeyState::Off)]
                .map(|(keysym, state)| {
                    let key = TriggerKey {
                        keysym,
                        modifier: 0,
                        modifier_mask: 0,
                    };
                    (key, state)
                })
                .to_vec(),
        };
        let mut out = Vec::new();
        out.extend_from_slice(&2u32.to_ne_bytes());
        for (key, _) in &keys.triggers {
            out.extend(write_to_vec(key));
        }
        for (_, state) in &keys.triggers {
            out.extend(write_to_vec(state));
        }
        assert_eq!(read::<HotKeyTriggers>(&out).unwrap(), keys);
        // A count no message could hold.
        assert!(read::<HotKeyTriggers>(&[0xff; 64]).is_err());
    }

    /// Trek: a message of any bytes is read or refused, whatever lengths it says it has: every
    /// opcode over random bytes, and each of a few good messages with bytes changed and cut short.
    #[test]
    fn any_bytes_at_all() {
        let mut state = 0x2026_1216_u64;
        let mut next = |below: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % below as u64) as usize
        };
        for round in 0..200_000 {
            let mut message: Vec<u8> = match round % 4 {
                0 => OPEN_REPLY.to_vec(),
                1 => b"\x4b\x00\x08\x00\x01\x00\x02\x00\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x02\x00ab\x04\x00\x00\x00\x02\x00\x00\x00".to_vec(),
                2 => b"\x3f\x00\x05\x00\x01\x00\x02\x00\x03\x00\x08\x00\x1b$(CGQ1[\x00\x00\x00\x00".to_vec(),
                _ => (0..4 + next(60)).map(|_| next(256) as u8).collect(),
            };
            if round % 4 == 3 {
                message[0] = (round / 4) as u8;
            }
            for _ in 0..next(6) {
                let at = next(message.len());
                // Lengths are what breaks: mostly small numbers, and the largest there is.
                message[at] = [0, 1, 2, 4, 0x7f, 0xff, next(256) as u8][next(7)];
            }
            message.truncate(message.len() - next(message.len()) * (next(4) / 3));
            let _ = read::<Request>(&message);
            let _ = read::<HotKeyTriggers>(&message);
            let _ = read::<StatusContent>(&message);
            let _ = read::<InputStyleList>(&message);
        }
    }

    #[test]
    fn set_event_mask() {
        let req = Request::SetEventMask {
            input_method_id: 2,
            input_context_id: 1,
            forward_event_mask: 3,
            synchronous_event_mask: 4294967292,
        };
        let out = write_to_vec(&req);
        assert_eq!(
            out,
            [37, 0, 3, 0, 2, 0, 1, 0, 3, 0, 0, 0, 252, 255, 255, 255]
        );
        assert_eq!(req, read::<Request>(&out).unwrap());
    }

    #[test]
    fn attr_size() {
        let list = InputStyleList {
            styles: vec![InputStyle::PREEDIT_POSITION | InputStyle::STATUS_AREA],
        };

        assert_eq!(list.size(), 8);

        let attr = Attribute {
            id: 0,
            value: write_to_vec(list),
        };

        assert_eq!(attr.size(), 12);
    }

    #[test]
    fn im_reply() {
        let req = Request::GetImValuesReply {
            input_method_id: 3,
            im_attributes: vec![Attribute {
                id: 0,
                value: write_to_vec(InputStyleList {
                    styles: vec![InputStyle::PREEDIT_POSITION | InputStyle::STATUS_AREA],
                }),
            }],
        };

        let out = write_to_vec(&req);
        assert_eq!(req.size(), out.len());

        let new_req = read(&out).unwrap();

        assert_eq!(req, new_req);
    }

    #[test]
    fn spot_attr() {
        let value = [4, 0, 4, 0, 0, 0, 0, 0];

        let attr = read::<Attribute>(&value).unwrap();

        assert_eq!(attr.id, 4);
        assert_eq!(read::<Point>(&attr.value).unwrap(), Point { x: 0, y: 0 });
    }

    #[test]
    fn read_error() {
        let req: Request = read(&[
            20, 0, 7, 0, 2, 0, 1, 0, 3, 0, 2, 0, 16, 0, 0, 0, 105, 110, 118, 97, 108, 105, 100, 32,
            105, 109, 32, 115, 116, 121, 108, 101,
        ])
        .unwrap();

        assert_eq!(
            req,
            Request::Error {
                input_method_id: 2,
                input_context_id: 1,
                flag: ErrorFlag::INPUT_METHOD_ID_VALID | ErrorFlag::INPUT_CONTEXT_ID_VALID,
                code: ErrorCode::BadStyle,
                detail: "invalid im style".into(),
            }
        );
    }

    #[test]
    fn write_get_im_values() {
        let req = Request::GetImValues {
            input_method_id: 1,
            im_attributes: vec![0],
        };

        let out = write_to_vec(&req);

        assert_eq!(out.len(), req.size());
    }

    #[test]
    fn write_forward_event() {
        let req = Request::ForwardEvent {
            input_method_id: 0,
            input_context_id: 0,
            flag: ForwardEventFlag::empty(),
            serial_number: 0,
            xev: XEvent {
                response_type: 0,
                detail: 0,
                sequence: 0,
                time: 0,
                root: 0,
                event: 0,
                child: 0,
                root_x: 0,
                root_y: 0,
                event_x: 0,
                event_y: 0,
                state: 0,
                same_screen: false,
            },
        };
        assert_eq!(req.size(), 4 + 8 + 32);

        let out = write_to_vec(&req);
        assert!(out.starts_with(b"\x3c\x00\x0a\x00"));
    }

    #[test]
    fn write_create_ic() {
        let req = Request::CreateIc {
            input_method_id: 2,
            ic_attributes: Vec::new(),
        };
        let out = write_to_vec(&req);
        assert_eq!(out, b"\x32\x00\x01\x00\x02\x00\x00\x00");
    }

    #[test]
    fn write_connect_reply() {
        let req = Request::ConnectReply {
            server_minor_protocol_version: 0,
            server_major_protocol_version: 1,
        };
        let out = write_to_vec(&req);
        assert_eq!(out, b"\x02\x00\x01\x00\x01\x00\x00\x00");
    }

    const OPEN_REPLY: &[u8] = b"\x1f\x00\x59\x00\x01\x00\x18\x00\x00\x00\x0a\x00\x0f\x00\x71\x75\x65\x72\x79\x49\x6e\x70\x75\x74\x53\x74\x79\x6c\x65\x00\x00\x00\x44\x01\x00\x00\x01\x00\x03\x00\x0a\x00\x69\x6e\x70\x75\x74\x53\x74\x79\x6c\x65\x02\x00\x05\x00\x0c\x00\x63\x6c\x69\x65\x6e\x74\x57\x69\x6e\x64\x6f\x77\x00\x00\x03\x00\x05\x00\x0b\x00\x66\x6f\x63\x75\x73\x57\x69\x6e\x64\x6f\x77\x00\x00\x00\x04\x00\x03\x00\x0c\x00\x66\x69\x6c\x74\x65\x72\x45\x76\x65\x6e\x74\x73\x00\x00\x05\x00\xff\x7f\x11\x00\x70\x72\x65\x65\x64\x69\x74\x41\x74\x74\x72\x69\x62\x75\x74\x65\x73\x00\x06\x00\xff\x7f\x10\x00\x73\x74\x61\x74\x75\x73\x41\x74\x74\x72\x69\x62\x75\x74\x65\x73\x00\x00\x07\x00\x0d\x00\x07\x00\x66\x6f\x6e\x74\x53\x65\x74\x00\x00\x00\x08\x00\x0b\x00\x04\x00\x61\x72\x65\x61\x00\x00\x09\x00\x0b\x00\x0a\x00\x61\x72\x65\x61\x4e\x65\x65\x64\x65\x64\x0a\x00\x03\x00\x08\x00\x63\x6f\x6c\x6f\x72\x4d\x61\x70\x00\x00\x0b\x00\x03\x00\x0b\x00\x73\x74\x64\x43\x6f\x6c\x6f\x72\x4d\x61\x70\x00\x00\x00\x0c\x00\x03\x00\x0a\x00\x66\x6f\x72\x65\x67\x72\x6f\x75\x6e\x64\x0d\x00\x03\x00\x0a\x00\x62\x61\x63\x6b\x67\x72\x6f\x75\x6e\x64\x0e\x00\x03\x00\x10\x00\x62\x61\x63\x6b\x67\x72\x6f\x75\x6e\x64\x50\x69\x78\x6d\x61\x70\x00\x00\x0f\x00\x0c\x00\x0c\x00\x73\x70\x6f\x74\x4c\x6f\x63\x61\x74\x69\x6f\x6e\x00\x00\x10\x00\x03\x00\x09\x00\x6c\x69\x6e\x65\x53\x70\x61\x63\x65\x00\x11\x00\x00\x00\x15\x00\x73\x65\x70\x61\x72\x61\x74\x6f\x72\x6f\x66\x4e\x65\x73\x74\x65\x64\x4c\x69\x73\x74\x00";

    fn open_reply_value() -> Request {
        Request::OpenReply {
            input_method_id: 1,
            im_attrs: vec![Attr {
                id: 0,
                ty: AttrType::Style,
                name: AttributeName::QueryInputStyle,
            }],
            ic_attrs: vec![
                Attr {
                    id: 1,
                    ty: AttrType::Long,
                    name: AttributeName::InputStyle,
                },
                Attr {
                    id: 2,
                    ty: AttrType::Window,
                    name: AttributeName::ClientWindow,
                },
                Attr {
                    id: 3,
                    ty: AttrType::Window,
                    name: AttributeName::FocusWindow,
                },
                Attr {
                    id: 4,
                    ty: AttrType::Long,
                    name: AttributeName::FilterEvents,
                },
                Attr {
                    id: 5,
                    ty: AttrType::NestedList,
                    name: AttributeName::PreeditAttributes,
                },
                Attr {
                    id: 6,
                    ty: AttrType::NestedList,
                    name: AttributeName::StatusAttributes,
                },
                Attr {
                    id: 7,
                    ty: AttrType::XFontSet,
                    name: AttributeName::FontSet,
                },
                Attr {
                    id: 8,
                    ty: AttrType::XRectangle,
                    name: AttributeName::Area,
                },
                Attr {
                    id: 9,
                    ty: AttrType::XRectangle,
                    name: AttributeName::AreaNeeded,
                },
                Attr {
                    id: 10,
                    ty: AttrType::Long,
                    name: AttributeName::ColorMap,
                },
                Attr {
                    id: 11,
                    ty: AttrType::Long,
                    name: AttributeName::StdColorMap,
                },
                Attr {
                    id: 12,
                    ty: AttrType::Long,
                    name: AttributeName::Foreground,
                },
                Attr {
                    id: 13,
                    ty: AttrType::Long,
                    name: AttributeName::Background,
                },
                Attr {
                    id: 14,
                    ty: AttrType::Long,
                    name: AttributeName::BackgroundPixmap,
                },
                Attr {
                    id: 15,
                    ty: AttrType::XPoint,
                    name: AttributeName::SpotLocation,
                },
                Attr {
                    id: 16,
                    ty: AttrType::Long,
                    name: AttributeName::LineSpace,
                },
                Attr {
                    id: 17,
                    ty: AttrType::Separator,
                    name: AttributeName::SeparatorofNestedList,
                },
            ],
        }
    }

    #[test]
    fn read_open_reply() {
        assert_eq!(read::<Request>(OPEN_REPLY).unwrap(), open_reply_value());
    }

    #[test]
    fn size_open_reply() {
        assert_eq!(open_reply_value().size(), OPEN_REPLY.len());
    }

    #[test]
    fn write_open_reply() {
        let value = open_reply_value();
        let out = write_to_vec(&value);
        assert_eq!(OPEN_REPLY.len(), out.len());
        assert_eq!(OPEN_REPLY, out);
        let new: Request = read(&out).unwrap();
        assert_eq!(value, new);
    }
}
