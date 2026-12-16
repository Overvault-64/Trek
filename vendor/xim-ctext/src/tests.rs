use crate::{decode, utf8_to_compound_text};
use std::format;
use std::string::String;
use std::vec::Vec;

/// A string read in full, with nothing left out.
#[track_caller]
fn reads(octets: &[u8], text: &str) {
    let decoded = decode(octets);
    assert_eq!(decoded.text, text, "{octets:02x?}");
    assert_eq!(decoded.lost, 0, "{octets:02x?}");
}

/// A string with something in it that can't be read: the rest, and how many octets were left out.
#[track_caller]
fn reads_some(octets: &[u8], text: &str, lost: usize) {
    let decoded = decode(octets);
    assert_eq!(
        (decoded.text.as_str(), decoded.lost),
        (text, lost),
        "{octets:02x?}"
    );
}

fn from_hex(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

/// (locale, octets, text) of every line of fixtures/libx11.txt.
fn fixtures() -> Vec<(&'static str, Vec<u8>, String)> {
    include_str!("../fixtures/libx11.txt")
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| {
            let mut parts = line.splitn(3, ' ');
            let mut next = || parts.next().unwrap();
            let (locale, octets) = (next(), from_hex(next()));
            let text = next()
                .replace("\\t", "\t")
                .replace("\\n", "\n")
                .replace("\\\\", "\\");
            (locale, octets, text)
        })
        .collect()
}

#[test]
fn what_libx11_writes_is_read_back() {
    let fixtures = fixtures();
    assert!(fixtures.len() > 100);
    for (locale, octets, mut text) in fixtures {
        if locale == "zh_HK" {
            // Its Big5 has one code for each of these pairs.
            for (written, read) in [('〜', "～"), ('‖', "∥"), ('‾', "￣")] {
                text = text.replace(written, read);
            }
        }
        let decoded = decode(&octets);
        assert_eq!(decoded.text, text, "{locale} {octets:02x?}");
        assert_eq!(decoded.lost, 0, "{locale} {octets:02x?}");
    }
}

/// Every character libX11 can write, in every locale that picks its sets differently. Reads the
/// files `fixtures/generate.py --all DIR` makes, so only where TREK_LIBX11_CHARACTERS names DIR.
#[test]
fn every_character_libx11_writes() {
    let Some(dir) = std::env::var_os("TREK_LIBX11_CHARACTERS") else {
        return;
    };
    let mut written = std::collections::BTreeMap::<String, Vec<char>>::new();
    for file in std::fs::read_dir(dir).unwrap() {
        let path = file.unwrap().path();
        for line in std::fs::read_to_string(&path).unwrap().lines() {
            let (code, octets) = line.split_once(' ').unwrap();
            let character = char::from_u32(u32::from_str_radix(code, 16).unwrap()).unwrap();
            written.entry(octets.into()).or_default().push(character);
        }
    }
    assert!(written.len() > 100_000, "only {} texts", written.len());
    // Hong Kong's Big5 has several characters at some codes (㊤ is written as 上), and those that
    // were private before Unicode had them, which are read as what they are now.
    let private = |c: &char| matches!(c, '\u{E000}'..='\u{F8FF}');
    let wrong: Vec<_> = written
        .iter()
        .filter(|(_, characters)| !characters.iter().all(private))
        .filter_map(|(octets, characters)| {
            let decoded = decode(&from_hex(octets));
            let read = decoded.text.chars().collect::<Vec<_>>();
            let right = decoded.lost == 0 && read.len() == 1 && characters.contains(&read[0]);
            (!right).then(|| format!("{characters:?} {octets} {decoded:x?}"))
        })
        .collect();
    assert!(
        wrong.is_empty(),
        "{} of {}: {:#?}",
        wrong.len(),
        written.len(),
        &wrong[..wrong.len().min(80)]
    );
}

/// The commit in the crash report's shape: a Chinese word as libX11 writes it in a UTF-8 locale.
#[test]
fn chinese_and_korean() {
    reads(b"\x1b$(A\x44\x63\x3a\x43", "你好");
    reads(b"\x1b$(A\x44\x63\x1b$(C\x7b\x3f", "你好");
    reads(b"\x1b$(C\x47\x51\x31\x5b", "한글");
    reads(b"\x1b$(A\x44\x63\x1b(B, ok", "你, ok");
}

#[test]
fn every_set_works_in_the_other_half_too() {
    reads(b"\x1b$)A\xc4\xe3\xba\xc3 ok \xc4\xe3", "你好 ok 你");
    reads(b"\x1b$)C\xc7\xd1\xb1\xb9", "한국");
    reads(b"\x1b$)B\xc5\xec\xb5\xfe", "東京");
    reads(b"\x1b$(D\x30\x21\x1b$)D\xb0\xa2", "丂丄");
    reads(b"\x1b)I\xca\xdd\x1b(I\x4a\x5d", "ﾊﾝﾊﾝ");
    reads(b"\x1b(J\\~a\x1b(B\\~a", "¥‾a\\~a");
    // Both halves at once, each with its own set.
    reads(b"\x1b$(B\x1b-F\x45\x6c\xc1\x35\x7e\xc2", "東Α京Β");
}

#[test]
fn the_parts_of_iso_8859() {
    reads(b"\xe9", "é");
    for (last, octet, character) in [
        (b'A', 0xE9, "é"),
        (b'B', 0xB1, "ą"),
        (b'C', 0xA1, "Ħ"),
        (b'D', 0xBA, "ē"),
        (b'F', 0xE1, "α"),
        (b'G', 0xC7, "ا"),
        (b'H', 0xE0, "א"),
        (b'L', 0xB6, "Ж"),
        (b'M', 0xFD, "ı"),
        (b'T', 0xA1, "ก"),
        (b'V', 0xE0, "ā"),
        (b'Y', 0xE0, "ą"),
        (b'_', 0xF0, "ŵ"),
        (b'b', 0xA4, "€"),
        (b'f', 0xAA, "Ș"),
    ] {
        reads(
            &[b'a', 0x1B, b'-', last, octet, b'b'],
            &format!("a{character}b"),
        );
    }
}

#[test]
fn utf8_segments() {
    for text in ["", "가나다", "👍🏽 ok\n"] {
        reads(&utf8_to_compound_text(text), text);
    }
    // ibus ends what libX11 couldn't write with nothing at all.
    reads("\x1b%G你好👍".as_bytes(), "你好👍");
    reads(b"\x1b%G", "");
    // The sets from before it are back after it.
    reads(b"\x1b$(A\x1b-F\x1b%G\xc3\xa9\x1b%@\x44\x63\xe1", "é你α");
    reads_some(b"\x1b%Ga\xff\xe4\xbd\x1b%@b", "ab", 3);
}

#[test]
fn extended_segments() {
    reads(b"\x1b%/2\x80\x8bbig5-0\x02\xa7\x41\xa6\x6e!", "你好!");
    reads(b"\x1b%/2\x80\x8aGBK-0\x02\x81\x40\xc4\xe3", "丂你");
    reads(b"\x1b%/4\x80\x93gb18030.2000-1\x02\x81\x39\xee\x39", "㐀");
    reads(b"\x1b%/1\x80\x88koi8-r\x02\xf1", "Я");
    // One this doesn't know, or of a kind of its own, is skipped by its length: whatever is in it.
    reads_some(b"a\x1b%/1\x80\x86x-y\x02\x1b(b", "ab", 6);
    reads_some(b"a\x1b%/7\x80\x83\x1b$(b", "ab", 3);
    // Its name alone; a character cut in half; a length past the end.
    reads_some(b"a\x1b%/2\x80\x86big5-0b", "ab", 6);
    reads_some(b"\x1b%/2\x80\x8abig5-0\x02\xa7\x41\xa6b", "你b", 1);
    reads_some(b"\x1b%/2\xff\xffbig5-0\x02\xa7\x41", "你", 0);
    // No length: nothing up to the next escape sequence.
    reads_some(b"a\x1b%/2big5-0\x02\xa7\x41\x1b(Bb", "ab", 13);
}

#[test]
fn directions_and_versions_say_nothing() {
    reads(b"\x1b# 0\x9b1]ab\x9b2]\x1b-H\xe0\x9b]\x9b]", "abא");
}

#[test]
fn what_cannot_be_read_is_left_out() {
    // A set this doesn't have (CNS 11643), then one it has.
    reads_some(b"\x1b$(G\x44\x21\x44\x22 \x1b(Bok", " ok", 4);
    reads_some(b"\x1b(0qq\x1b(Bok", "ok", 2);
    reads_some(b"\x1b(!Bqq\x1b$(!Aqq\x1b(Bok", "ok", 4);
    // Half a character at the end, before a newline, before another set.
    reads_some(b"\x1b$(A\x44\x63\x3a", "你", 1);
    reads_some(b"\x1b$(A\x44\x63\x3a\n\x3a\x43", "你\n好", 1);
    reads_some(b"\x1b$(A\x3a\x1b(Bok", "ok", 1);
    // A place in a set with no character.
    reads_some(b"\x1b$(A\x2f\x21\x44\x63", "你", 2);
    // Control characters, and escapes of no use or cut short.
    reads_some(b"a\x00\x07\r\x7f\x80b\tc\n", "ab\tc\n", 5);
    reads_some(b"a\x1bcb", "ab", 2);
    reads_some(b"a\x1b", "a", 1);
    reads_some(b"a\x1b$", "a", 2);
    reads_some(b"a\x1b$(", "a", 3);
    reads_some(b"a\x1b\x1b(Bb", "ab", 1);
    reads_some(b"a\x9b", "a", 1);
    reads_some(b"a\x9b12mb", "ab", 4);
}

/// Octets of every kind, in strings made of the pieces that mean something: none may panic, and
/// nothing but text comes out.
#[test]
fn any_octets_at_all() {
    const PIECES: &[&[u8]] = &[
        b"\x1b",
        b"\x1b$",
        b"\x1b$(",
        b"\x1b$(A",
        b"\x1b$(B",
        b"\x1b$(C",
        b"\x1b$(D",
        b"\x1b$)A",
        b"\x1b$(G",
        b"\x1b$(a",
        b"\x1b$(q",
        b"\x1b(B",
        b"\x1b(J",
        b"\x1b)I",
        b"\x1b-F",
        b"\x1b-~",
        b"\x1b%G",
        b"\x1b%@",
        b"\x1b%/2",
        b"\x1b%/2\x80\x8bbig5-0\x02",
        b"\x1b%/0\xff\xff",
        b"\x1b%/4\x80\x93gb18030.2000-1\x02",
        b"\x9b",
        b"\x9b1]",
        b"\x02",
        b"\x80\x80",
        b"\xe4\xbd\xa0",
    ];
    // A xorshift: the same strings on every run.
    let mut state = 0x2026_1216_u64;
    let mut next = |below: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % below as u64) as usize
    };
    for _ in 0..200_000 {
        let mut octets = Vec::new();
        for _ in 0..next(8) {
            match next(3) {
                0 => octets.extend_from_slice(PIECES[next(PIECES.len())]),
                1 => octets.extend((0..next(5)).map(|_| next(256) as u8)),
                _ => octets.extend((0..next(6)).map(|_| 0x21 + next(0x5E) as u8)),
            }
        }
        let decoded = decode(&octets);
        assert!(
            decoded.lost <= octets.len(),
            "{:02x?} {:?}",
            octets,
            decoded
        );
        assert!(
            !decoded
                .text
                .contains(|c: char| c.is_control() && c != '\t' && c != '\n'),
            "{:02x?} {:?}",
            octets,
            decoded
        );
    }
    // Every pair of octets, alone and after a set of two octets a character.
    for (a, b) in (0..=255).flat_map(|a| (0..=255).map(move |b| (a, b))) {
        decode(&[a, b]);
        for set in [
            &b"\x1b$(A"[..],
            b"\x1b$)C",
            b"\x1b$(B",
            b"\x1b$)D",
            b"\x1b%G",
            b"\x1b%/1",
        ] {
            decode(&[set, &[a, b]].concat());
        }
    }
}
