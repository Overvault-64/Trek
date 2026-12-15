//! A reader of JSON as models actually write it: one that always ends with whatever can be read.
//!
//! What a strict parser refuses is mended only where its meaning is plain: comments, quotes of
//! any kind, keys without quotes, raw newlines in text, commas missing or left over, brackets
//! missing or left over, text around the object. A value the text stops in the middle of is
//! left out (`cut`), never finished. Members keep the order they were written in, and numbers
//! the digits they were written with.
//!
//! The web remote and the iPhone (both with `viz-read.js`) read the same way, step
//! for step; `fixtures/viz-broken.json` holds all three to it.

/// The most text read, in characters: past it a block counts as cut short.
pub(crate) const MAX_CHARS: usize = 256 * 1024;
/// How deep lists and objects are followed.
const MAX_DEPTH: usize = 32;
/// How many strings without an end are looked for to the end of the text. Past it each ends at
/// its own line, so a block of nothing but loose quotes still reads in linear time.
const MAX_LOOSE: usize = 32;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Node {
    Null,
    Bool(bool),
    /// The value, and its digits as written.
    Number(f64, String),
    Text(String),
    List(Vec<Node>),
    Object(Vec<(String, Node)>),
}

impl Node {
    /// As JSON. Of a key written twice, the last counts.
    pub(crate) fn value(&self) -> serde_json::Value {
        use serde_json::Value;
        match self {
            Node::Null => Value::Null,
            Node::Bool(b) => Value::Bool(*b),
            Node::Number(n, written) => written
                .parse()
                .map(Value::Number)
                .or_else(|_| {
                    serde_json::Number::from_f64(*n)
                        .map(Value::Number)
                        .ok_or(())
                })
                .unwrap_or(Value::Null),
            Node::Text(t) => Value::String(t.clone()),
            Node::List(items) => Value::Array(items.iter().map(Node::value).collect()),
            Node::Object(members) => Value::Object(
                members
                    .iter()
                    .map(|(name, value)| (name.clone(), value.value()))
                    .collect(),
            ),
        }
    }
}

pub(crate) struct Reading {
    pub root: Option<Node>,
    /// The text ended before the block did.
    pub cut: bool,
    /// There was more in the block than its first object.
    pub extra: bool,
    /// Something was nested too deep to follow.
    pub deep: bool,
    /// An object has the same key twice.
    pub repeats: bool,
}

/// Whitespace, controls and the invisible marks that come with pasted text.
pub(crate) fn is_space(c: char) -> bool {
    matches!(
        c as u32,
        0..=0x20
            | 0x7f..=0xa0
            | 0x1680
            | 0x2000..=0x200b
            | 0x2028
            | 0x2029
            | 0x202f
            | 0x205f
            | 0x3000
            | 0xfeff
    )
}

pub(crate) fn trim(text: &str) -> &str {
    text.trim_matches(is_space)
}

fn is_quote(c: char) -> bool {
    matches!(
        c,
        '"' | '\'' | '`' | '\u{201c}' | '\u{201d}' | '\u{201e}' | '\u{2018}' | '\u{2019}'
    )
}

/// Whether `close` can end a string `open` began.
fn closes(open: char, close: char) -> bool {
    match open {
        '\u{201c}' | '\u{201d}' | '\u{201e}' => {
            matches!(close, '"' | '\u{201c}' | '\u{201d}' | '\u{201e}')
        }
        '\u{2018}' | '\u{2019}' => matches!(close, '\'' | '\u{2018}' | '\u{2019}'),
        _ => open == close,
    }
}

/// `text` is a number as JSON writes one.
fn is_json_number(text: &str) -> bool {
    let b = text.as_bytes();
    let digits = |mut i: usize| {
        let start = i;
        while b.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        (i, i - start)
    };
    let i = usize::from(b.first() == Some(&b'-'));
    let (mut i, n) = digits(i);
    if n == 0 {
        return false;
    }
    if b.get(i) == Some(&b'.') {
        let (end, n) = digits(i + 1);
        if n == 0 {
            return false;
        }
        i = end;
    }
    if matches!(b.get(i), Some(b'e' | b'E')) {
        i += 1;
        if matches!(b.get(i), Some(b'+' | b'-')) {
            i += 1;
        }
        let (end, n) = digits(i);
        if n == 0 {
            return false;
        }
        i = end;
    }
    i == b.len()
}

/// A word without quotes: a literal, a number, or text.
fn bare(token: &str) -> Node {
    match token.to_ascii_lowercase().as_str() {
        "true" => return Node::Bool(true),
        "false" => return Node::Bool(false),
        "null" | "none" | "undefined" | "nil" => return Node::Null,
        _ => {}
    }
    let mut number = token.strip_prefix('+').unwrap_or(token).to_string();
    if number.bytes().any(|b| b == b'_') && number.bytes().all(|b| b.is_ascii_digit() || b == b'_')
    {
        number.retain(|c| c != '_');
    }
    if number.starts_with('.') {
        number.insert(0, '0');
    }
    if number.ends_with('.') {
        number.pop();
    }
    if is_json_number(&number)
        && let Ok(value) = number.parse::<f64>()
    {
        return Node::Number(value, number);
    }
    Node::Text(token.to_string())
}

struct Reader {
    c: Vec<char>,
    i: usize,
    /// The lists (true) and objects open around the one being read.
    open: Vec<bool>,
    loose: usize,
    /// The object's own braces were left out, so the text's end is its end.
    unbraced: bool,
    cut: bool,
    deep: bool,
    repeats: bool,
}

pub(crate) fn read(payload: &str, known_key: impl Fn(&str) -> bool) -> Reading {
    let mut c: Vec<char> = payload.chars().take(MAX_CHARS + 1).collect();
    let over = c.len() > MAX_CHARS;
    c.truncate(MAX_CHARS);
    // Without the newline that ends a fence's last line: a number cut off before it isn't whole.
    while c.last().copied().is_some_and(is_space) {
        c.pop();
    }
    let mut r = Reader {
        c,
        i: 0,
        open: Vec::new(),
        loose: 0,
        unbraced: false,
        cut: false,
        deep: false,
        repeats: false,
    };
    let mut extra = false;
    let root = r.root(known_key, &mut extra);
    // Lines without braces that repeat a key or start with a dash are some other notation,
    // whose lists this would run together.
    let other =
        r.unbraced && (r.repeats || payload.lines().any(|line| trim(line).starts_with("- ")));
    Reading {
        root: root.filter(|_| !other),
        cut: r.cut || over,
        extra,
        deep: r.deep,
        repeats: r.repeats,
    }
}

impl Reader {
    fn at(&self, i: usize) -> Option<char> {
        self.c.get(i).copied()
    }

    fn here(&self) -> Option<char> {
        self.at(self.i)
    }

    /// Past whitespace and comments.
    fn gap(&mut self) {
        loop {
            while self.here().is_some_and(is_space) {
                self.i += 1;
            }
            match (self.here(), self.at(self.i + 1)) {
                (Some('/'), Some('/')) => {
                    while self.here().is_some_and(|c| c != '\n') {
                        self.i += 1;
                    }
                }
                (Some('/'), Some('*')) => {
                    self.i += 2;
                    while self.i < self.c.len()
                        && !(self.here() == Some('*') && self.at(self.i + 1) == Some('/'))
                    {
                        self.i += 1;
                    }
                    self.i = (self.i + 2).min(self.c.len());
                }
                _ => return,
            }
        }
    }

    fn fence(&self) -> bool {
        matches!(self.here(), Some('`' | '~'))
            && self.at(self.i + 1) == self.here()
            && self.at(self.i + 2) == self.here()
    }

    fn line(&mut self) {
        while self.here().is_some_and(|c| c != '\n') {
            self.i += 1;
        }
    }

    fn root(&mut self, known_key: impl Fn(&str) -> bool, extra: &mut bool) -> Option<Node> {
        self.gap();
        // A ```json line of its own inside the block.
        while self.fence() {
            self.line();
            self.gap();
        }
        self.here()?;
        let start = self.i;
        let mut root = match self.here() {
            Some('{' | '[') => self.value()?,
            _ if self.begins_with_key(&known_key) => {
                // The opening brace is missing.
                self.unbraced = true;
                let mut members = Vec::new();
                self.members(&mut members);
                Node::Object(members)
            }
            _ => {
                let rest = &self.c[start..];
                let found = rest
                    .iter()
                    .position(|c| *c == '{')
                    .or_else(|| rest.iter().position(|c| *c == '['))?;
                *extra = rest[..found].iter().any(|c| c.is_alphanumeric());
                self.i = start + found;
                self.value()?
            }
        };
        // What follows: closers and fences left over, members after a brace closed too early,
        // or something else altogether.
        loop {
            self.gap();
            match self.here() {
                None => break,
                Some('}' | ']') => self.i += 1,
                Some(',') => {
                    self.i += 1;
                    self.gap();
                    if let Node::Object(members) = &mut root
                        && self.begins_with_key(&|_: &str| true)
                    {
                        self.members(members);
                    }
                }
                Some(_) if self.fence() => {
                    while matches!(self.here(), Some('`' | '~')) {
                        self.i += 1;
                    }
                }
                Some(_) => {
                    *extra |= self.c[self.i..].iter().any(|c| c.is_alphanumeric());
                    break;
                }
            }
        }
        Some(root)
    }

    /// A key and its colon come next (a key without quotes must be one `known` says is).
    fn begins_with_key(&mut self, known: &dyn Fn(&str) -> bool) -> bool {
        let (start, cut, loose) = (self.i, self.cut, self.loose);
        let key = match self.here() {
            Some(q) if is_quote(q) => self.string(q),
            Some(_) => Some(self.bare_key()).filter(|key| known(key)),
            None => None,
        };
        self.gap();
        let yes = key.is_some() && self.here() == Some(':');
        (self.i, self.cut, self.loose) = (start, cut, loose);
        yes
    }

    /// A key without quotes, or with only one of them.
    fn bare_key(&mut self) -> String {
        let start = self.i;
        while self
            .here()
            .is_some_and(|c| !matches!(c, ':' | '=' | ',' | '{' | '}' | '[' | ']' | '\n'))
        {
            self.i += 1;
        }
        let key: String = self.c[start..self.i].iter().collect();
        key.trim_matches(|c| is_space(c) || is_quote(c)).to_string()
    }

    /// The members of an object, past its closing brace.
    fn members(&mut self, out: &mut Vec<(String, Node)>) {
        loop {
            self.gap();
            let Some(c) = self.here() else {
                self.cut |= !(self.unbraced && self.open.is_empty());
                return;
            };
            match c {
                '}' => {
                    self.i += 1;
                    return;
                }
                // A list around this closes: the brace was left out.
                ']' if self.enclosed(true) => return,
                ',' | ';' | ':' | '=' | ']' => {
                    self.i += 1;
                    continue;
                }
                '{' | '[' => {
                    // A value without a key.
                    let Some(value) = self.value() else { return };
                    self.push(out, String::new(), value);
                    continue;
                }
                _ => {}
            }
            let quoted = is_quote(c);
            let key = if quoted {
                match self.string(c) {
                    Some(key) => key,
                    None => return,
                }
            } else {
                let key = self.bare_key();
                if key.is_empty() {
                    self.i += 1;
                    continue;
                }
                key
            };
            self.gap();
            match self.here() {
                Some(':' | '=') => {
                    self.i += 1;
                    if self.here() == Some('>') {
                        self.i += 1;
                    }
                    self.gap();
                    match self.here() {
                        None => {
                            self.cut |= !(self.unbraced && self.open.is_empty());
                            self.push(out, key, Node::Null);
                            return;
                        }
                        Some(',' | '}' | ']') => self.push(out, key, Node::Null),
                        Some(_) => {
                            let Some(value) = self.value() else { return };
                            self.push(out, key, value);
                        }
                    }
                }
                // The colon was left out.
                Some(c) if quoted && (c == '{' || c == '[' || is_quote(c)) => {
                    let Some(value) = self.value() else { return };
                    self.push(out, key, value);
                }
                // `"value": 1,200`: the rest of the number, not a key.
                Some(',' | '}' | ']') | None
                    if !quoted && key.bytes().all(|b| b.is_ascii_digit() || b == b'.') =>
                {
                    match out.last_mut() {
                        Some((_, value @ (Node::Number(..) | Node::Text(_)))) => {
                            let before = match &*value {
                                Node::Number(_, raw) | Node::Text(raw) => raw.clone(),
                                _ => String::new(),
                            };
                            *value = Node::Text(format!("{before},{key}"));
                        }
                        _ => self.push(out, key, Node::Null),
                    }
                }
                _ => self.push(out, key, Node::Null),
            }
        }
    }

    fn push(&mut self, out: &mut Vec<(String, Node)>, key: String, value: Node) {
        self.repeats |= !key.is_empty() && out.len() < 64 && out.iter().any(|(k, _)| *k == key);
        out.push((key, value));
    }

    /// A list (or an object) is open around the one being read.
    fn enclosed(&self, list: bool) -> bool {
        let around = self.open.len().saturating_sub(1);
        self.open[..around].contains(&list)
    }

    /// The elements of a list, past its closing bracket.
    fn elements(&mut self) -> Vec<Node> {
        let mut out = Vec::new();
        // A comma here follows nothing: the value before it was left out.
        let mut expecting = true;
        loop {
            self.gap();
            let Some(c) = self.here() else {
                self.cut = true;
                return out;
            };
            match c {
                ']' => {
                    self.i += 1;
                    return out;
                }
                '}' if self.enclosed(false) => return out,
                ',' => {
                    self.i += 1;
                    if expecting {
                        out.push(Node::Null);
                    }
                    expecting = true;
                    continue;
                }
                '}' | ':' | ';' => {
                    self.i += 1;
                    continue;
                }
                _ => {}
            }
            // `["label":"a", …]`: the object's opening brace was left out.
            if is_quote(c) && self.open.len() < MAX_DEPTH && self.begins_with_key(&|_: &str| true) {
                self.open.push(false);
                let mut members = Vec::new();
                self.members(&mut members);
                self.open.pop();
                out.push(Node::Object(members));
            } else {
                let Some(value) = self.value() else {
                    return out;
                };
                out.push(value);
            }
            expecting = false;
        }
    }

    /// The value that begins here; None when the text stops in the middle of it.
    fn value(&mut self) -> Option<Node> {
        let c = self.here()?;
        if c == '{' || c == '[' {
            if self.open.len() >= MAX_DEPTH {
                self.deep = true;
                self.skip();
                return Some(Node::Null);
            }
            self.i += 1;
            self.open.push(c == '[');
            let node = if c == '[' {
                Node::List(self.elements())
            } else {
                let mut members = Vec::new();
                self.members(&mut members);
                Node::Object(members)
            };
            self.open.pop();
            return Some(node);
        }
        if is_quote(c) {
            return self.string(c).map(Node::Text);
        }
        let start = self.i;
        while let Some(c) = self.here() {
            let spaced = self.i > start && is_space(self.c[self.i - 1]);
            if matches!(c, ',' | '{' | '}' | '[' | ']' | '\n')
                || (spaced && is_quote(c))
                || (c == '/' && matches!(self.at(self.i + 1), Some('/' | '*')))
            {
                break;
            }
            self.i += 1;
        }
        if self.i == start {
            return Some(Node::Null);
        }
        let token: String = self.c[start..self.i].iter().collect();
        let token = token.trim_matches(|c| is_space(c) || is_quote(c));
        let node = bare(token);
        let ended = self.here().is_some() || (self.unbraced && self.open.is_empty());
        if !ended && !matches!(node, Node::Bool(_) | Node::Null) {
            // 12 may have been on its way to 128.
            self.cut = true;
            return None;
        }
        Some(node)
    }

    /// Past a list or object too deep to follow.
    fn skip(&mut self) {
        let (mut depth, mut quoted) = (0usize, false);
        while let Some(c) = self.here() {
            self.i += 1;
            match c {
                '\\' if quoted => self.i += 1,
                '"' => quoted = !quoted,
                '{' | '[' if !quoted => depth += 1,
                '}' | ']' if !quoted => {
                    depth -= 1;
                    if depth == 0 {
                        return;
                    }
                }
                _ => {}
            }
        }
        self.cut = true;
    }

    /// The string that begins at the quote `open`; None when the text stops inside it. A quote
    /// ends it only where something can follow, so `"the "best" one"` reads whole.
    fn string(&mut self, open: char) -> Option<String> {
        self.i += 1;
        let start = self.i;
        let mut out = String::new();
        let mut line_end = None;
        loop {
            let Some(c) = self.here() else {
                break;
            };
            if c == '\\' {
                self.i += 1;
                self.escape(&mut out);
                continue;
            }
            if closes(open, c) && self.can_close() {
                self.i += 1;
                return Some(out);
            }
            if c == '\n' && line_end.is_none() {
                line_end = Some((self.i, out.len()));
                if self.loose > MAX_LOOSE {
                    break;
                }
            }
            out.push(c);
            self.i += 1;
        }
        // No end: its line's, when there are lines after it.
        match line_end {
            Some((at, len)) if at > start => {
                self.loose += 1;
                self.i = at;
                out.truncate(len);
                let end = out.trim_end_matches(|c| is_space(c) || c == ',').len();
                out.truncate(end);
                Some(out)
            }
            _ => {
                self.i = self.c.len();
                self.cut = true;
                None
            }
        }
    }

    /// The quote here ends its string: what follows can follow a string.
    fn can_close(&self) -> bool {
        let mut j = self.i + 1;
        while self.at(j).is_some_and(is_space) {
            j += 1;
        }
        match self.at(j) {
            None | Some(',' | ':' | ']' | '}') => true,
            Some('/') => matches!(self.at(j + 1), Some('/' | '*')),
            // Something new after a space: only the comma was left out.
            Some(c) => j > self.i + 1 && (is_quote(c) || c == '{' || c == '['),
        }
    }

    fn escape(&mut self, out: &mut String) {
        let Some(c) = self.here() else { return };
        self.i += 1;
        match c {
            '"' | '\\' | '/' | '\'' => out.push(c),
            'b' => out.push('\u{8}'),
            'f' => out.push('\u{c}'),
            'n' => out.push('\n'),
            'r' => out.push('\r'),
            't' => out.push('\t'),
            'u' => {
                let Some(first) = self.hex4() else {
                    out.push_str("\\u");
                    return;
                };
                let mut code = first;
                if (0xd800..0xdc00).contains(&first) {
                    let back = self.i;
                    let low = (self.here() == Some('\\') && self.at(self.i + 1) == Some('u'))
                        .then(|| {
                            self.i += 2;
                            self.hex4()
                        })
                        .flatten()
                        .filter(|low| (0xdc00..0xe000).contains(low));
                    match low {
                        Some(low) => code = 0x10000 + ((first - 0xd800) << 10) + (low - 0xdc00),
                        None => self.i = back,
                    }
                }
                out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
            }
            other => {
                out.push('\\');
                out.push(other);
            }
        }
    }

    fn hex4(&mut self) -> Option<u32> {
        let mut value = 0;
        for k in 0..4 {
            value = value * 16 + self.at(self.i + k)?.to_digit(16)?;
        }
        self.i += 4;
        Some(value)
    }
}
