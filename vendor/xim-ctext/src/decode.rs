//! Trek: COMPOUND_TEXT to UTF-8, the whole string (upstream reads one segment of UTF-8 or
//! JIS X 0208 and gives an error for the rest, which its callers panicked on).
//!
//! The format is the X Consortium's "Compound Text Encoding" 1.1: ISO 2022 with two character sets
//! at work at any time, GL for octets 0x20 to 0x7F and GR for 0xA0 to 0xFF, which start as the two
//! halves of ISO 8859-1 and are changed by escape sequences. UTF-8 segments (`ESC % G` to
//! `ESC % @`) and extended segments (`ESC % / F`, a length, an encoding's name, its text) come in
//! between and leave GL and GR as they were. libX11 writes all of these
//! (`Xutf8TextListToTextProperty`, what ibus and others make a commit with), and the characters
//! here are the ones its tables mean (`differs_from_libx11`).

use alloc::string::String;
use encoding_rs::Encoding;

const ESC: u8 = 0x1B;
const CSI: u8 = 0x9B;
/// Ends an extended segment's encoding name.
const STX: u8 = 0x02;

/// What [`decode`] read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Decoded {
    pub text: String,
    /// How many octets stood for nothing this can read (a character set it doesn't know, a broken
    /// sequence, a control character). They're left out of `text`; 0 for a string read in full.
    pub lost: usize,
}

/// Read a COMPOUND_TEXT string. Any octets at all will do: what can't be read is left out, and
/// counted.
pub fn decode(bytes: &[u8]) -> Decoded {
    let mut decoder = Decoder {
        out: Decoded::default(),
        gl: Set::Ascii,
        gr: Set::Latin1,
        utf8: false,
    };
    let mut rest = bytes;
    while let Some((&first, after)) = rest.split_first() {
        rest = match first {
            ESC => decoder.escape(after),
            _ if decoder.utf8 => decoder.utf8(rest),
            CSI => decoder.control_sequence(after),
            0x00..=0x1F | 0x80..=0x9F => {
                decoder.push(char::from(first));
                after
            }
            _ => decoder.graphic(rest),
        };
    }
    decoder.out
}

/// A character set GL or GR can be.
#[derive(Clone, Copy)]
enum Set {
    Ascii,
    /// ASCII with a yen sign and an overline (JIS X 0201's left half).
    JisRoman,
    /// Halfwidth katakana (JIS X 0201's right half).
    JisKatakana,
    Latin1,
    /// The right half of another part of ISO 8859.
    Iso8859(&'static Encoding),
    Gb2312,
    KsC5601,
    JisX0208,
    JisX0212,
    /// One this can't read, at this many octets a character.
    Unknown(usize),
}

impl Set {
    /// The set `ESC ( F` or `ESC ) F` names.
    fn with_94(last: u8) -> Self {
        match last {
            b'B' => Set::Ascii,
            b'J' => Set::JisRoman,
            b'I' => Set::JisKatakana,
            _ => Set::Unknown(1),
        }
    }

    /// The set `ESC - F` names.
    fn with_96(last: u8) -> Self {
        Set::Iso8859(match last {
            b'A' => return Set::Latin1,
            b'B' => encoding_rs::ISO_8859_2,
            b'C' => encoding_rs::ISO_8859_3,
            b'D' => encoding_rs::ISO_8859_4,
            b'F' => encoding_rs::ISO_8859_7,
            b'G' => encoding_rs::ISO_8859_6,
            b'H' => encoding_rs::ISO_8859_8,
            b'L' => encoding_rs::ISO_8859_5,
            // ISO 8859-9 and -11: their right halves are these code pages' from 0xA0 on.
            b'M' => encoding_rs::WINDOWS_1254,
            b'T' => encoding_rs::WINDOWS_874,
            b'V' => encoding_rs::ISO_8859_10,
            b'Y' => encoding_rs::ISO_8859_13,
            b'_' => encoding_rs::ISO_8859_14,
            b'b' => encoding_rs::ISO_8859_15,
            b'f' => encoding_rs::ISO_8859_16,
            _ => return Set::Unknown(1),
        })
    }

    /// The set `ESC $ ( F` or `ESC $ ) F` names.
    fn with_94n(last: u8) -> Self {
        match last {
            b'A' => Set::Gb2312,
            b'B' => Set::JisX0208,
            b'C' => Set::KsC5601,
            b'D' => Set::JisX0212,
            // The spec's width for each column of final octets.
            0x60..=0x6F => Set::Unknown(3),
            0x70..=0x7E => Set::Unknown(4),
            _ => Set::Unknown(2),
        }
    }

    /// Octets a character.
    fn width(self) -> usize {
        match self {
            Set::Gb2312 | Set::KsC5601 | Set::JisX0208 | Set::JisX0212 => 2,
            Set::Unknown(width) => width,
            _ => 1,
        }
    }

    /// Whether an octet (its high bit off) can be part of a character: 94 values, or 96.
    fn holds(self, code: u8) -> bool {
        match self {
            Set::Latin1 | Set::Iso8859(_) => (0x20..=0x7F).contains(&code),
            _ => (0x21..=0x7E).contains(&code),
        }
    }

    /// The character of `width()` octets, their high bits off.
    fn character(self, code: &[u8]) -> Option<char> {
        match (self, code) {
            (Set::JisRoman, b"\\") => Some('¥'),
            (Set::JisRoman, b"~") => Some('‾'),
            (Set::Ascii | Set::JisRoman, &[c]) => Some(char::from(c)),
            (Set::JisKatakana, &[c @ 0x21..=0x5F]) => char::from_u32(0xFF61 + u32::from(c) - 0x21),
            (Set::Latin1, &[c]) => Some(char::from(c | 0x80)),
            (Set::Iso8859(encoding), &[c]) => one(encoding, &[c | 0x80]),
            (_, &[a, b]) => differs_from_libx11(self, u16::from_be_bytes([a, b])).or_else(|| {
                let (a, b) = (a | 0x80, b | 0x80);
                match self {
                    // GBK has private characters where GB 2312 has none.
                    Set::Gb2312 => one(encoding_rs::GBK, &[a, b])
                        .filter(|c| !matches!(c, '\u{E000}'..='\u{F8FF}')),
                    Set::KsC5601 => one(encoding_rs::EUC_KR, &[a, b]),
                    Set::JisX0208 => one(encoding_rs::EUC_JP, &[a, b]),
                    Set::JisX0212 => one(encoding_rs::EUC_JP, &[0x8F, a, b]),
                    _ => None,
                }
            }),
            _ => None,
        }
    }
}

/// The codes libX11 (Unicode's own tables for these sets) and encoding_rs (the web's) give
/// different characters, as libX11 has them: it's what wrote the text. Every other code it writes
/// is the same in both, as a run over all of its characters says (`every_character_libx11_writes`
/// in tests.rs).
fn differs_from_libx11(set: Set, code: u16) -> Option<char> {
    Some(match (set, code) {
        (Set::Gb2312, 0x2124) => '\u{30FB}',
        (Set::Gb2312, 0x212A) => '\u{2015}',
        (Set::JisX0208, 0x2141) => '\u{301C}',
        (Set::JisX0208, 0x2142) => '\u{2016}',
        (Set::JisX0208, 0x215D) => '\u{2212}',
        (Set::JisX0208, 0x2171) => '\u{00A2}',
        (Set::JisX0208, 0x2172) => '\u{00A3}',
        (Set::JisX0208, 0x224C) => '\u{00AC}',
        _ => return None,
    })
}

/// The same for Big5. Taiwan's has kana, Cyrillic and numbers where the web's has ETEN's, which
/// has the same ones in other places.
fn big5_differs_from_libx11(hong_kong: bool, code: u16) -> Option<char> {
    let from = |first: char, at: u16| char::from_u32(u32::from(first) + u32::from(code - at));
    if hong_kong {
        return match code {
            0xA1C2 => Some('\u{0305}'),
            0xA258 => Some('∘'),
            _ => None,
        };
    }
    match code {
        0xA145 => Some('•'),
        0xA14E => Some('､'),
        0xA1C2 => Some('\u{203E}'),
        0xA1E3 => Some('∼'),
        0xA1F2 => Some('♁'),
        0xA1F3 => Some('☉'),
        0xA241 => Some('／'),
        0xA242 => Some('＼'),
        0xC6A1 => Some('ヾ'),
        0xC6A2..=0xC6A3 => from('ゝ', 0xC6A2),
        0xC6A4 => Some('々'),
        0xC6A5..=0xC6F7 => from('ぁ', 0xC6A5),
        0xC6F8..=0xC6FE => from('ァ', 0xC6F8),
        // The second octet goes from 0x7E to 0xA1.
        0xC740..=0xC77E => from('\u{30A8}', 0xC740),
        0xC7A1..=0xC7B0 => from('\u{30E7}', 0xC7A1),
        0xC7B1..=0xC7B2 => from('Д', 0xC7B1),
        0xC7B3 => Some('Ё'),
        0xC7B4..=0xC7BA => from('Ж', 0xC7B4),
        0xC7BB..=0xC7CD => from('У', 0xC7BB),
        0xC7CE => Some('ё'),
        0xC7CF..=0xC7E8 => from('ж', 0xC7CF),
        0xC7E9..=0xC7F2 => from('①', 0xC7E9),
        0xC7F3..=0xC7FC => from('⑴', 0xC7F3),
        _ => None,
    }
}

/// The one character these octets are in an encoding.
fn one(encoding: &'static Encoding, octets: &[u8]) -> Option<char> {
    let text = encoding.decode_without_bom_handling_and_without_replacement(octets)?;
    let mut chars = text.chars();
    chars.next().filter(|_| chars.next().is_none())
}

/// The encoding an extended segment names, as libX11 does: its character set's X font name.
fn extended_encoding(name: &[u8]) -> Option<&'static Encoding> {
    Some(match name.to_ascii_lowercase().as_slice() {
        b"big5-0" | b"big5hkscs-0" => encoding_rs::BIG5,
        b"gbk-0" => encoding_rs::GBK,
        b"gb18030.2000-0" | b"gb18030.2000-1" => encoding_rs::GB18030,
        b"koi8-r" => encoding_rs::KOI8_R,
        b"koi8-u" => encoding_rs::KOI8_U,
        b"microsoft-cp1251" => encoding_rs::WINDOWS_1251,
        b"microsoft-cp1255" => encoding_rs::WINDOWS_1255,
        b"microsoft-cp1256" => encoding_rs::WINDOWS_1256,
        // XFree86 3 had no escape sequence for these two.
        b"iso8859-14" => encoding_rs::ISO_8859_14,
        b"iso8859-15" => encoding_rs::ISO_8859_15,
        _ => return None,
    })
}

struct Decoder {
    out: Decoded,
    gl: Set,
    gr: Set,
    /// Between `ESC % G` and `ESC % @`.
    utf8: bool,
}

/// Each reads from the octets it's given and returns the ones after what it read.
impl Decoder {
    /// Compound text has no control characters but a tab and a newline.
    fn push(&mut self, character: char) {
        if character.is_control() && !matches!(character, '\t' | '\n') {
            self.out.lost += 1;
        } else {
            self.out.text.push(character);
        }
    }

    fn push_str(&mut self, text: &str) {
        for character in text.chars() {
            self.push(character);
        }
    }

    /// After an ESC: intermediate octets (0x20 to 0x2F) and a final one.
    fn escape<'a>(&mut self, after: &'a [u8]) -> &'a [u8] {
        let length = after
            .iter()
            .take_while(|b| matches!(b, 0x20..=0x2F))
            .count();
        let (intermediate, rest) = after.split_at(length);
        let (last, rest) = match rest.split_first() {
            Some((&last @ 0x30..=0x7E, rest)) => (last, rest),
            // Cut short or broken: the octet that isn't a final one is read again, as text.
            _ => {
                self.out.lost += 1 + length;
                return rest;
            }
        };
        match intermediate {
            b"%/" => return self.extended(last, rest),
            b"%" if last == b'G' => self.utf8 = true,
            b"%" if last == b'@' => self.utf8 = false,
            b"(" => self.gl = Set::with_94(last),
            b")" => self.gr = Set::with_94(last),
            b"-" => self.gr = Set::with_96(last),
            b"$(" => self.gl = Set::with_94n(last),
            b"$)" => self.gr = Set::with_94n(last),
            // ISO 2022's older, shorter form, for the sets it was defined with.
            b"$" if matches!(last, b'@'..=b'B') => self.gl = Set::with_94n(last),
            // Sets with a second intermediate octet: none is in use, and their text isn't GL's or
            // GR's present set's.
            [b'(', ..] => self.gl = Set::Unknown(1),
            [b')' | b'-', ..] => self.gr = Set::Unknown(1),
            [b'$', b'(', ..] => self.gl = Set::Unknown(2),
            [b'$', b')', ..] => self.gr = Set::Unknown(2),
            // The version of Compound Text that follows, and whether its extensions matter.
            [b'#', _] => {}
            _ => self.out.lost += 2 + length,
        }
        rest
    }

    /// After `ESC % / F`: two octets of length, then that many of a name, STX and text.
    fn extended<'a>(&mut self, last: u8, rest: &'a [u8]) -> &'a [u8] {
        let (length, rest) = match rest {
            [m @ 0x80..=0xFF, l @ 0x80..=0xFF, rest @ ..] => {
                (usize::from(m & 0x7F) * 128 + usize::from(l & 0x7F), rest)
            }
            // No length to skip it by: up to the next escape sequence.
            _ => {
                let skipped = rest.iter().position(|b| *b == ESC).unwrap_or(rest.len());
                self.out.lost += 4 + skipped;
                return &rest[skipped..];
            }
        };
        let (segment, rest) = rest.split_at(length.min(rest.len()));
        let mut parts = segment.splitn(2, |b| *b == STX);
        let name = parts.next().unwrap_or_default();
        let encoding = extended_encoding(name);
        match (encoding, parts.next()) {
            // 0 to 4 are octets a character; the spec keeps the finals after them for segments
            // of other kinds, to be skipped by their length.
            (Some(encoding), Some(text)) if matches!(last, b'0'..=b'4') => {
                if encoding == encoding_rs::BIG5 {
                    self.big5(name.len() > b"big5-0".len(), text);
                } else {
                    self.encoded(encoding, text);
                }
            }
            _ => self.out.lost += segment.len(),
        }
        rest
    }

    fn big5(&mut self, hong_kong: bool, octets: &[u8]) {
        let mut rest = octets;
        while !rest.is_empty() {
            let length = if rest[0] < 0x80 { 1 } else { 2 };
            let (code, after) = rest.split_at(length.min(rest.len()));
            let differs = match code {
                &[a, b] => big5_differs_from_libx11(hong_kong, u16::from_be_bytes([a, b])),
                _ => None,
            };
            match differs {
                Some(character) => self.push(character),
                None => self.encoded(encoding_rs::BIG5, code),
            }
            rest = after;
        }
    }

    /// Text in an encoding of its own, without what isn't valid in it.
    fn encoded(&mut self, encoding: &'static Encoding, octets: &[u8]) {
        let mut decoder = encoding.new_decoder_without_bom_handling();
        let mut rest = octets;
        loop {
            // Room for all of `rest`, so a call ends at its end or at a malformed sequence.
            let room = decoder
                .max_utf8_buffer_length_without_replacement(rest.len())
                .unwrap_or(0);
            let mut text = String::with_capacity(room);
            let (result, read) =
                decoder.decode_to_string_without_replacement(rest, &mut text, true);
            self.push_str(&text);
            rest = &rest[read..];
            match result {
                encoding_rs::DecoderResult::Malformed(length, _) => {
                    self.out.lost += usize::from(length);
                }
                encoding_rs::DecoderResult::InputEmpty => break,
                encoding_rs::DecoderResult::OutputFull => {
                    self.out.lost += rest.len();
                    break;
                }
            }
        }
    }

    /// UTF-8 up to the next escape sequence (or the end: ibus ends its own segment there).
    fn utf8<'a>(&mut self, bytes: &'a [u8]) -> &'a [u8] {
        let end = bytes.iter().position(|b| *b == ESC).unwrap_or(bytes.len());
        let (text, rest) = bytes.split_at(end);
        for chunk in text.utf8_chunks() {
            self.push_str(chunk.valid());
            self.out.lost += chunk.invalid().len();
        }
        rest
    }

    /// After a CSI: the direction of the text that follows (`1 ]`, `2 ]`, `]`), which its
    /// characters say anyway, or another sequence of ISO 6429's form.
    fn control_sequence<'a>(&mut self, after: &'a [u8]) -> &'a [u8] {
        let length = after
            .iter()
            .take_while(|b| matches!(b, 0x20..=0x3F))
            .count();
        let (parameters, rest) = after.split_at(length);
        match rest.split_first() {
            Some((b']', rest)) if matches!(parameters, b"" | b"1" | b"2") => rest,
            Some((0x40..=0x7E, rest)) => {
                self.out.lost += 2 + length;
                rest
            }
            _ => {
                self.out.lost += 1 + length;
                rest
            }
        }
    }

    /// A character of GL's or GR's set.
    fn graphic<'a>(&mut self, bytes: &'a [u8]) -> &'a [u8] {
        let half = bytes[0] & 0x80;
        let set = if half == 0 { self.gl } else { self.gr };
        // A space is one whatever GL is.
        if bytes[0] == b' ' {
            self.out.text.push(' ');
            return &bytes[1..];
        }
        let mut code = [0; 4];
        let mut length = 0;
        for byte in bytes.iter().take(set.width()) {
            if byte & 0x80 != half || !set.holds(byte & 0x7F) {
                break;
            }
            code[length] = byte & 0x7F;
            length += 1;
        }
        match set.character(&code[..length]) {
            Some(character) if length == set.width() => self.push(character),
            // Nothing there, or cut short by an octet that can't be part of it.
            _ => {
                length = length.max(1);
                self.out.lost += length;
            }
        }
        &bytes[length..]
    }
}
