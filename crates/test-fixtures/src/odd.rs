//! Odd texts for the tests that check nothing Trek reads can end it (crates/trek-app/tests/
//! odd_texts.rs): marks put together at random, lines that begin blocks, and real documents and
//! JSON with pieces cut out, doubled or put in. The same seed always gives the same texts.

use serde_json::{Value, json};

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

/// What begins, ends or underlines a block of Markdown. The parser's own mistakes were in how
/// these follow each other, line after line, not in long texts.
const BLOCKS: &[&str] = &[
    "a", "a", "a", "-", "-", "=", "=", "--", "===", "- ", "* ", "1. ", "2) ", "- [ ] ", "# ", "> ",
    "```", "~~~", "$$", "|a|", "|-|", "<", "<b>", "<!--", "[a]: b", "[^1]: ", "'", "*", "`", "  ",
    "    ", "\t",
];

/// What a title is made of. Its lines are read on their own, and what's in it isn't a link.
const TITLE: &[&str] = &[
    "a",
    " ",
    "  ",
    "\t",
    "\n",
    "\n",
    " \n",
    "\r\n",
    "\n> ",
    "\n  ",
    "me@a.b",
    "x@y",
    "www.a.b",
    "https://a.b/c",
    "*b*",
    "`c`",
    "\\",
    "\\\n",
    "&amp;",
    "$x$",
    "[y](z)",
    "<i>",
    "|",
    "~~s~~",
    "é",
    "本",
    "!",
];

/// What a formula is made of: commands that take words, and line breaks where they're words too.
const FORMULA: &[&str] = &[
    "x",
    "1",
    "+",
    " ",
    "\n",
    "\n",
    "\r\n",
    "\\",
    "\\\n",
    "\\\\",
    "\\\\\n",
    "{",
    "}",
    "^",
    "_",
    "&",
    "^2",
    "_{ij}",
    "\\frac{a}{b}",
    "\\frac",
    "\\sqrt",
    "\\sqrt[3]{x}",
    "\\text{if\n so}",
    "\\text{",
    "\\mathrm{d\n}",
    "\\operatorname{a\nb}",
    "\\ref{eq\n1}",
    "\\label{eq:1}",
    "\\tag{",
    "\\begin{aligned}\n",
    "\\end{aligned}",
    "\\begin{pmatrix}",
    "\\end{pmatrix}",
    "\\begin{no\nsuch}",
    "\\left(",
    "\\right)",
    "\\left",
    "\\sum_{i=1}^{n}",
    "\\alpha",
    "\\nosuch",
    "\\,",
    "%",
    "é",
    "本",
    "👩‍👩‍👧",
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

    /// A few short lines of blocks, from one to four kinds of them and now and then another: the
    /// same few beside each other is what a longer list hides.
    pub fn lines(&mut self) -> String {
        let some: Vec<&str> = (0..1 + self.below(4)).map(|_| self.one(BLOCKS)).collect();
        let mut t = String::new();
        for _ in 0..2 + self.below(6) {
            for _ in 0..1 + self.below(5) / 3 {
                t += if self.below(4) == 0 {
                    self.one(BLOCKS)
                } else {
                    self.one(&some)
                };
            }
            if self.below(6) > 0 {
                t.push('\n');
            }
        }
        t
    }

    /// Links, pictures and definitions with titles of anything, over any lines.
    pub fn titles(&mut self) -> String {
        let mut t = String::new();
        for _ in 0..1 + self.below(4) {
            t += self.one(&["", "- ", "> ", "# ", "|a|\n|-|\n|", "1. ", "*", "\n\n"]);
            t += self.one(&[
                "[x](s ",
                "![x](s ",
                "[](<s t> ",
                "[x]: s ",
                "![me@a.b](me@a.b ",
                "[^n]: [x](s ",
            ]);
            let (open, close) = [("\"", "\""), ("'", "'"), ("(", ")")][self.below(3)];
            t += open;
            for _ in 0..1 + self.below(7) {
                t += self.one(TITLE);
            }
            t += close;
            t += self.one(&[")", ")", " )", "\n)", "", ") tail \nmore"]);
        }
        t
    }

    /// Formulas in every kind of brackets they come in, in a line and on lines of their own.
    pub fn formulas(&mut self) -> String {
        let mut t = String::new();
        for _ in 0..1 + self.below(3) {
            t += self.one(&["", "so ", "- ", "> ", "|a|\n|-|\n|", "\n\n"]);
            let (open, close) = [
                ("$", "$"),
                ("$", "$"),
                ("$$", "$$"),
                ("$$\n", "\n$$"),
                ("\\(", "\\)"),
                ("\\[", "\\]"),
                ("```math\n", "\n```\n"),
            ][self.below(7)];
            t += open;
            for _ in 0..1 + self.below(9) {
                t += self.one(FORMULA);
            }
            if self.below(8) > 0 {
                t += close;
            }
            t += self.one(&["", " ", ".", "\n", "\n\n"]);
        }
        t
    }

    /// Marks, lines of blocks, titles, formulas, or one of `docs` bent.
    pub fn text(&mut self, docs: &[&str], own: &[&str]) -> String {
        match self.below(6) {
            0 => self.lines(),
            4 => self.titles(),
            5 => self.formulas(),
            1 | 2 if !docs.is_empty() => {
                let d = self.one(docs);
                self.bent(d, own)
            }
            _ => self.marks(own),
        }
    }

    /// `value` with a few of the values in it taken out or changed for ones nobody expects there.
    pub fn json(&mut self, value: &Value) -> Value {
        let mut value = value.clone();
        for _ in 0..1 + self.below(3) {
            self.bend(&mut value);
        }
        value
    }

    fn bend(&mut self, value: &mut Value) {
        // Down to a value somewhere inside, a little less likely with each step.
        if self.below(6) > 0 {
            match value {
                Value::Array(all) if !all.is_empty() => {
                    let at = self.below(all.len());
                    match self.below(12) {
                        0 => drop(all.remove(at)),
                        1 => all.push(all[at].clone()),
                        2 => all.insert(at, Value::Null),
                        _ => self.bend(&mut all[at]),
                    }
                    return;
                }
                Value::Object(all) if !all.is_empty() => {
                    let at = self.below(all.len());
                    let key = all.keys().nth(at).expect("below len").clone();
                    match self.below(12) {
                        0 => drop(all.remove(&key)),
                        _ => self.bend(&mut all[&key]),
                    }
                    return;
                }
                _ => {}
            }
        }
        // Half of them of the same kind, so that a strict reader takes the rest of it.
        if self.below(2) == 0 {
            match value {
                Value::String(_) => *value = json!(self.text(&[ANSWER], &[])),
                Value::Bool(on) => *on = !*on,
                Value::Number(_) => {
                    let odd = [0, 1, 7, 1000, u32::MAX as u64, i64::MAX as u64];
                    *value = json!(odd[self.below(6)]);
                }
                _ => {}
            }
            return;
        }
        *value = match self.below(14) {
            0 => Value::Null,
            1 => json!(self.below(2) == 0),
            2 => json!(0),
            3 => json!(-1),
            4 => json!(u64::MAX),
            5 => json!(i64::MIN),
            6 => json!(1e308),
            7 => json!(u32::MAX),
            8 => json!([]),
            9 => json!({}),
            10 => json!([value.clone()]),
            11 => json!(""),
            _ => json!(self.text(&[ANSWER], &[])),
        };
    }
}
