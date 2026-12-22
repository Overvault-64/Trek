//! Odd texts for the tests that check nothing Trek reads can end it (crates/trek-app/tests/
//! odd_texts.rs): marks put together at random, and real documents with pieces cut out, doubled
//! or put in. The same seed always gives the same texts.

/// A document with every kind of thing an agent writes in one, to bend.
pub const ANSWER: &str = include_str!("odd.md");

/// A source of odd texts, and of the choices a test makes along the way.
#[derive(Clone)]
pub struct Odd(u64);

/// What makes trouble in any reader: marks, half-open pairs, wide and joined characters.
pub const MARKS: &[&str] = &[
    "a",
    "word ",
    " ",
    "  ",
    "    ",
    "\n",
    "\n",
    "\n",
    "\n\n",
    "\r\n",
    "\t",
    "-",
    "--",
    "---",
    "- ",
    "* ",
    "1. ",
    "2) ",
    "999999999999. ",
    "=",
    "===",
    "#",
    "# ",
    "###### ",
    "> ",
    ">",
    "`",
    "``",
    "```",
    "```rust\n",
    "```diff\n",
    "~~~",
    "|",
    "|a|",
    "|-|",
    "|:-:|",
    "<",
    "</",
    "<b>",
    "</b>",
    "<br/>",
    "<!--",
    "-->",
    "<details><summary>",
    "<mark>",
    "<span style=\"color: red\">",
    "<img src=\"a.png\">",
    "<table><tr><td>",
    "[",
    "]",
    "](",
    "[a]: u",
    "[^1]",
    "[^1]: ",
    "(",
    ")",
    "![",
    "![a](b.png)",
    "*",
    "**",
    "***",
    "_",
    "__",
    "$",
    "$$",
    "\\",
    "\\(",
    "\\)",
    "\\[",
    "\\]",
    "&",
    "&amp;",
    "&#0;",
    "&#x110000;",
    "http://a.b",
    "https://github.com/a/b/pull/1",
    "file:///tmp/a%20b",
    "/tmp/a b.png",
    "C:\\x\\y.rs",
    "src/a.rs:12",
    "me@a.b",
    "- [ ] ",
    "- [x] ",
    "'",
    "\"",
    "~~",
    "é",
    "ß",
    "İ",
    "ﬀ",
    "日本",
    "👩‍👩‍👧",
    "🇩🇪",
    "\u{200d}",
    "\u{200b}",
    "\u{301}",
    "\u{202e}",
    "\u{feff}",
    "\u{0}",
    "\u{1b}[31m",
    "\u{1b}[",
    "\u{2028}",
    "\u{fffc}",
    "…",
    "—",
    "0",
    "-1",
    "1e999",
    "18446744073709551616",
    "%",
    "%zz",
    ":",
    ";",
    ",",
    ".",
    "@",
    "{",
    "}",
    "{}",
    "[]",
    "null",
    "true",
];

impl Odd {
    /// The texts `seed` gives.
    pub fn new(seed: u64) -> Self {
        Odd(seed.wrapping_mul(0x9E3779B97F4A7C15) | 1)
    }
    fn next(&mut self) -> u64 {
        let s = &mut self.0;
        *s ^= *s << 13;
        *s ^= *s >> 7;
        *s ^= *s << 17;
        *s
    }

    /// Below `n`.
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }

    /// One of `of`.
    pub fn one<'a, T: ?Sized>(&mut self, of: &[&'a T]) -> &'a T {
        of[self.below(of.len())]
    }

    /// Marks in a row, most of them from `own` when there are any.
    pub fn marks(&mut self, own: &[&str]) -> String {
        let n = 2 + self.below(22);
        let mut t = String::new();
        for _ in 0..n {
            let m = if !own.is_empty() && self.below(3) > 0 {
                self.one(own)
            } else {
                self.one(MARKS)
            };
            let times = if self.below(60) == 0 {
                1 + self.below(80)
            } else {
                1
            };
            for _ in 0..times {
                t.push_str(m)
            }
        }
        t
    }

    fn at(&mut self, t: &str) -> usize {
        let mut i = self.below(t.len() + 1);
        while !t.is_char_boundary(i) {
            i -= 1
        }
        i
    }

    /// `doc` cut off, or with a piece taken out, doubled, or put in.
    pub fn bent(&mut self, doc: &str, own: &[&str]) -> String {
        let mut t = doc.to_string();
        if t.len() > 6000 {
            let a = self.at(&t);
            let mut b = (a + 200 + self.below(5000)).min(t.len());
            while !t.is_char_boundary(b) {
                b -= 1
            }
            if b > a {
                t = t[a..b].to_string();
            }
        }
        for _ in 0..1 + self.below(4) {
            let a = self.at(&t);
            let far = self.below(40);
            let mut b = (a + far).min(t.len());
            while !t.is_char_boundary(b) {
                b -= 1
            }
            let b = b.max(a);
            match self.below(5) {
                0 => t.truncate(a),
                1 => {
                    t.replace_range(a..b, "");
                }
                2 => {
                    let p = t[a..b].to_string();
                    t.insert_str(a, &p);
                }
                3 => {
                    let p = if !own.is_empty() && self.below(2) == 0 {
                        self.one(own)
                    } else {
                        self.one(MARKS)
                    };
                    t.insert_str(a, p);
                }
                _ => {
                    let p = self.one(MARKS);
                    t.replace_range(a..b, p);
                }
            }
        }
        t
    }

    /// Marks, or one of `docs` bent.
    pub fn text(&mut self, docs: &[&str], own: &[&str]) -> String {
        if docs.is_empty() || self.below(2) == 0 {
            self.marks(own)
        } else {
            let d = self.one(docs);
            self.bent(d, own)
        }
    }
}
