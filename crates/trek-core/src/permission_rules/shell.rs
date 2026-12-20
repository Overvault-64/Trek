//! A command line as a shell would see it, for permission rules: which programs it would run,
//! whatever the quoting. `rm -rf x; echo y`, `FOO=1 rm x`, `\rm x`, `$(rm x)` and
//! `sh -c 'rm x'` all run `rm`.
//!
//! This isn't a shell. It reads the shapes that decide what runs (quotes, escapes, separators,
//! substitutions, redirects, here-documents, the programs that run other programs) and says
//! `opaque` about anything it can't follow, so a rule can fail closed: an opaque line counts as
//! matching a deny and as not matching an allow. Windows's `cmd` and PowerShell lines go through
//! the same reading; what they do differently (PowerShell's backtick escape, say) reads as
//! substitution or as unclosed, which fails closed too.

/// How far nested commands are followed (`sh -c "sh -c '…'"`) before the line counts as opaque.
const MAX_DEPTH: usize = 8;

/// How many brackets may stand open at once.
const MAX_BRACKETS: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WordKind {
    /// Exactly this text.
    Fixed,
    /// Has an unquoted glob or brace pattern: the shell turns it into other words.
    Glob,
    /// Holds something only known when it runs (`$X`, `$(…)`), which may split into several words.
    Dynamic,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Word {
    pub text: String,
    pub kind: WordKind,
    /// As written, where that held a backslash: on Windows `C:\\bin\\rm.exe` is a path, not escapes.
    pub raw: Option<String>,
    /// A `Dynamic` word that is still exactly one word, because its expansions are all in double
    /// quotes (`"$X"`, `"repos/$id/jobs"`): what's written around them. `None`: it may be any
    /// number of words (`$X`, `$(…)`, a pattern), or it's known.
    pub one_word: Option<Around>,
    /// Another program puts text here when it runs (`{}` of `find -exec` or `xargs -I{}`), so a
    /// deny reads it as any words at all. Its kind stays as written, for Trek's other rules.
    pub filled_in: bool,
}

/// The text written before a one-word expansion's first expansion and after its last:
/// `"repos/$id/jobs"` starts `repos/` and ends `/jobs`, whatever `$id` holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Around {
    pub before: String,
    pub after: String,
}

impl Word {
    pub(super) fn fixed(text: impl Into<String>) -> Word {
        Word {
            text: text.into(),
            kind: WordKind::Fixed,
            raw: None,
            one_word: None,
            filled_in: false,
        }
    }

    pub(super) fn dynamic(text: impl Into<String>) -> Word {
        Word {
            text: text.into(),
            kind: WordKind::Dynamic,
            raw: None,
            one_word: None,
            filled_in: false,
        }
    }

    /// Whether the program it names is known: it's known itself, or it's one word whose end is a
    /// path (`"$HOME/bin/gh"` runs a `gh`, whatever `$HOME` holds).
    pub fn names_program(&self) -> bool {
        !self.filled_in
            && match self.kind {
                WordKind::Fixed => true,
                WordKind::Glob => false,
                WordKind::Dynamic => self
                    .one_word
                    .as_ref()
                    .is_some_and(|around| around.after.contains(['/', '\\'])),
            }
    }
}

/// One simple command of a line.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Part {
    /// `FOO=1` before the command.
    pub assignments: Vec<Word>,
    pub words: Vec<Word>,
    /// Its output goes to a file (`> x`), not just the terminal or `/dev/null`.
    pub writes: bool,
    /// A shell that only runs what's in a string (`sh -c '…'`, `eval '…'`), whose contents are
    /// parts of their own: an allow needs to cover those, not this.
    pub transparent: bool,
    /// Words after this index may be a command it runs (`sudo`, `xargs`, `timeout 5`). Where the
    /// wrapped command starts isn't known without knowing each tool's flags, so a deny tries each
    /// place it could.
    pub wraps_from: Option<usize>,
    /// Code it runs that Trek can't read as a command line (`python -c '…'`): a deny looks for
    /// its words anywhere in it.
    pub code: Option<String>,
    /// Files it reads from a redirect (`< x`, `<> x`).
    pub reads: Vec<Word>,
    /// Read from a string that may not be a command at all: a word with spaces after a program
    /// that runs another one but not a string (`timeout 30 gh api x --jq '.a[] | .b'`). A deny
    /// counts it only where its words, as written, are the deny's.
    pub guessed: bool,
    /// Words from its input go after its own when it runs (`xargs gh pr`).
    pub more_from_input: bool,
    /// Text its standard input gets, from a here-document or here-string.
    stdin: Option<Word>,
    /// The here-document that will fill `stdin`, while the parser hasn't reached it.
    heredoc: Option<usize>,
}

impl Part {
    /// The command as words, for showing what a rule caught.
    pub fn display(&self) -> String {
        self.assignments
            .iter()
            .chain(self.words.iter())
            .map(|w| w.text.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// The program's own name: `/bin/RM.exe` is `rm` (macOS and Windows find programs whatever
    /// their case).
    pub fn program(&self) -> Option<String> {
        self.words.first().map(|w| program_name(&w.text))
    }
}

/// A line's commands, including the ones inside it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Line {
    pub parts: Vec<Part>,
    /// Why some of it can't be read (an unclosed quote, a shell fed from a pipe). `None`: all of
    /// it could.
    pub opaque: Option<&'static str>,
    /// `opaque` only because of a string that may not be a command at all (see
    /// [`Part::guessed`]).
    pub opaque_guessed: bool,
}

impl Line {
    /// Some of it can't be read, for `why`; `guessed`: only in a string that may not run.
    fn not_read(&mut self, why: &'static str, guessed: bool) {
        // A reason that surely counts goes before one that only might.
        if self.opaque.is_none() || (self.opaque_guessed && !guessed) {
            self.opaque = Some(why);
            self.opaque_guessed = guessed;
        }
    }

    /// `inner`'s commands, read from a string this line runs (or, `guessed`, may run).
    fn absorb(&mut self, inner: Line, guessed: bool) {
        if let Some(why) = inner.opaque {
            self.not_read(why, guessed || inner.opaque_guessed);
        }
        self.parts.extend(inner.parts.into_iter().map(|mut part| {
            part.guessed |= guessed;
            part
        }));
    }
}

/// `/usr/bin/GIT.EXE` → `git`. zsh's `=git` is git's own path.
pub fn program_name(word: &str) -> String {
    let word = word.strip_prefix('=').unwrap_or(word);
    let base = word.rsplit(['/', '\\']).next().unwrap_or(word);
    let lower = base.to_lowercase();
    for ext in [".exe", ".cmd", ".bat", ".com", ".ps1"] {
        if let Some(stem) = lower.strip_suffix(ext) {
            return stem.to_string();
        }
    }
    lower
}

pub fn parse(line: &str) -> Line {
    parse_at(line, 0)
}

/// A command line as cmd.exe reads it: what `cmd /c` runs, and a line Trek runs in cmd.exe (its
/// own agent, on a PC without Git Bash). Its commands are followed as any line's are.
pub fn parse_cmd(line: &str) -> Line {
    parse_cmd_at(line, 0)
}

fn parse_cmd_at(line: &str, depth: usize) -> Line {
    let mut out = Line::default();
    if depth > MAX_DEPTH {
        out.opaque = Some("It nests commands too deeply to follow.");
        return out;
    }
    for part in read_cmd(line) {
        follow(part, &mut out, depth);
    }
    out
}

/// A cmd.exe line's simple commands. cmd.exe joins commands with `&`, `&&`, `||` and `|`, and
/// groups them in brackets; outside quotes `^` keeps the next character as it is (`d^el` is
/// `del`, `^&` an ampersand); `%NAME%`, and `!NAME!` with delayed expansion, is only known when
/// it runs, in quotes too; a command's name ends at `/`, `,`, `;` and `=` as well as a space
/// (`del/q x` runs `del`); a leading `@` only keeps it from being echoed. `if`, `for`, `call` and
/// `start` run a command given in their words, and `do` and `else` begin one.
fn read_cmd(line: &str) -> Vec<Part> {
    struct Reader {
        parts: Vec<Part>,
        part: Part,
        text: String,
        kind: WordKind,
        /// A word has begun (`""` is one, empty).
        open: bool,
        /// The word being read is a redirect's file (`true`: output), not an argument.
        redirect: Option<bool>,
    }
    impl Reader {
        fn end_word(&mut self) {
            if !self.open {
                return;
            }
            self.open = false;
            let word = Word {
                text: std::mem::take(&mut self.text),
                kind: std::mem::replace(&mut self.kind, WordKind::Fixed),
                raw: None,
                one_word: None,
                filled_in: false,
            };
            match self.redirect.take() {
                Some(true) if word.text.eq_ignore_ascii_case("nul") => {}
                Some(true) => self.part.writes = true,
                Some(false) => self.part.reads.push(word),
                None => self.part.words.push(word),
            }
        }
        fn end_part(&mut self) {
            self.end_word();
            let mut done = std::mem::take(&mut self.part);
            while let Some(first) = done.words.first_mut() {
                if let Some(rest) = first.text.strip_prefix('@') {
                    first.text = rest.to_string();
                }
                let opens = matches!(first.text.to_ascii_lowercase().as_str(), "do" | "else");
                if first.text.is_empty() || opens {
                    done.words.remove(0);
                    continue;
                }
                break;
            }
            if done
                .program()
                .is_some_and(|p| matches!(p.as_str(), "if" | "for" | "call" | "start"))
            {
                done.wraps_from = Some(1);
            }
            if !done.words.is_empty() {
                self.parts.push(done);
            }
        }
    }
    let chars: Vec<char> = line.chars().collect();
    let mut r = Reader {
        parts: vec![],
        part: Part::default(),
        text: String::new(),
        kind: WordKind::Fixed,
        open: false,
        redirect: None,
    };
    let mut quoted = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        // A variable is put in before cmd.exe reads anything else, in quotes too.
        if matches!(c, '%' | '!')
            && let Some(len) = cmd_variable(&chars[i..])
        {
            r.text.extend(&chars[i..i + len]);
            r.kind = WordKind::Dynamic;
            r.open = true;
            i += len;
            continue;
        }
        if quoted {
            if c == '"' {
                quoted = false;
            } else {
                r.text.push(c);
            }
            i += 1;
            continue;
        }
        // Still reading the command's own name.
        let in_name = r.part.words.is_empty() && r.redirect.is_none();
        match c {
            '"' => {
                quoted = true;
                r.open = true;
                i += 1;
            }
            '^' => {
                if let Some(&next) = chars.get(i + 1).filter(|n| !matches!(n, '\n' | '\r')) {
                    r.text.push(next);
                    r.open = true;
                }
                i += 2;
            }
            '&' | '|' => {
                r.end_part();
                i += if chars.get(i + 1) == Some(&c) { 2 } else { 1 };
            }
            '(' | ')' | '\n' | '\r' => {
                r.end_part();
                i += 1;
            }
            '>' | '<' => {
                // `2>`: the digits before it name a stream, not an argument.
                if r.open && r.kind == WordKind::Fixed && r.text.chars().all(|d| d.is_ascii_digit())
                {
                    r.text.clear();
                    r.open = false;
                } else {
                    r.end_word();
                }
                i += 1;
                if c == '>' && chars.get(i) == Some(&'>') {
                    i += 1;
                }
                // `>&2` goes to another stream, not a file.
                if chars.get(i) == Some(&'&') {
                    i += 1;
                    while chars.get(i).is_some_and(|d| d.is_ascii_digit()) {
                        i += 1;
                    }
                    continue;
                }
                r.redirect = Some(c == '>');
            }
            c if c.is_whitespace() => {
                r.end_word();
                i += 1;
            }
            ',' | ';' | '=' if in_name => {
                r.end_word();
                i += 1;
            }
            '/' if in_name && r.open => {
                r.end_word();
                r.text.push('/');
                r.open = true;
                i += 1;
            }
            _ => {
                r.text.push(c);
                r.open = true;
                i += 1;
            }
        }
    }
    r.end_part();
    r.parts
}

/// How long the variable at the start of `chars` is, if one is: `%NAME%` (any name), or
/// `!NAME!` (a plain one, as delayed expansion reads it). `%%` and a lone `%` aren't.
fn cmd_variable(chars: &[char]) -> Option<usize> {
    let mark = *chars.first()?;
    let len = chars[1..]
        .iter()
        .take(128)
        .position(|&c| c == mark || c == '\n')?;
    let name = &chars[1..1 + len];
    let plain = name
        .iter()
        .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | ':' | '~'));
    (chars.get(1 + len) == Some(&mark) && !name.is_empty() && (mark == '%' || plain))
        .then_some(len + 2)
}

fn parse_at(line: &str, depth: usize) -> Line {
    let mut out = Line::default();
    if depth > MAX_DEPTH {
        out.opaque = Some("It nests commands too deeply to follow.");
        return out;
    }
    let (parts, opaque) = read_all(line, depth);
    if let Some(why) = opaque {
        out.not_read(why, false);
    }
    for part in parts {
        follow(part, &mut out, depth);
    }
    out
}

/// A line's simple commands, as written (what they run inside them is `follow`'s).
fn read_all(line: &str, depth: usize) -> (Vec<Part>, Option<&'static str>) {
    let chars: Vec<char> = line.chars().collect();
    let mut p = Parser {
        chars: &chars,
        pos: 0,
        depth,
        nesting: 0,
        parts: vec![],
        opaque: None,
        pending: vec![],
        bodies: vec![],
        cases: 0,
        pattern_next: false,
        after_time: false,
    };
    p.list(None);
    if !p.pending.is_empty() {
        p.fail("A here-document never ends.");
    }
    let bodies = std::mem::take(&mut p.bodies);
    let mut parts = std::mem::take(&mut p.parts);
    for part in &mut parts {
        if let Some(body) = part.heredoc.take().and_then(|i| bodies.get(i).cloned()) {
            part.stdin = body;
        }
    }
    (parts, p.opaque)
}

struct Parser<'a> {
    chars: &'a [char],
    pos: usize,
    depth: usize,
    /// Brackets open right now: a line built to run the stack out reads as opaque instead.
    nesting: usize,
    parts: Vec<Part>,
    opaque: Option<&'static str>,
    /// Here-documents waiting for the end of their line: (delimiter, strip tabs, quoted, slot).
    pending: Vec<(String, bool, bool, usize)>,
    bodies: Vec<Option<Word>>,
    /// `case` commands open in the list being read.
    cases: usize,
    /// A `case` pattern comes next (after `case x in`, or after `;;`), not a command.
    pattern_next: bool,
    /// The command being read began with the reserved word `time`, whose flags come next.
    after_time: bool,
}

/// What a `$…` stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Expansion {
    /// Not an expansion: a lone `$` is a dollar.
    None,
    /// Text only known when it runs that is never split: `$'…'`, `$"…"`.
    One,
    /// Text only known when it runs: one word in double quotes, any number outside them.
    Text,
    /// Maybe several words even in double quotes: `"$@"`, `"${a[@]}"`, zsh's `"${(f)x}"`.
    Words,
}

/// Words that open or join a compound command rather than name a program.
const RESERVED: &[&str] = &[
    "if", "then", "elif", "else", "fi", "do", "done", "while", "until", "esac", "!", "time",
    "coproc",
];

impl Parser<'_> {
    fn peek(&self, ahead: usize) -> Option<char> {
        self.chars.get(self.pos + ahead).copied()
    }

    fn fail(&mut self, why: &'static str) {
        self.opaque.get_or_insert(why);
    }

    /// Commands, up to `close` (`$(…)`, a subshell) or the end.
    fn list(&mut self, close: Option<char>) {
        if self.nesting >= MAX_BRACKETS {
            self.fail("It nests commands too deeply to follow.");
            self.pos = self.chars.len();
            return;
        }
        self.nesting += 1;
        // A bracket's commands are a list of their own: a `case` in it ends in it.
        let cases = std::mem::replace(&mut self.cases, 0);
        let pattern_next = std::mem::replace(&mut self.pattern_next, false);
        self.list_inside(close);
        self.cases = cases;
        self.pattern_next = pattern_next;
        self.nesting -= 1;
    }

    fn list_inside(&mut self, close: Option<char>) {
        let mut cur = Part::default();
        // The command being read began with the reserved word `case`, written plainly.
        let mut case_head = false;
        loop {
            self.skip_blanks();
            let Some(c) = self.peek(0) else {
                if close.is_some() {
                    self.fail("A bracket never closes.");
                }
                self.finish(&mut cur);
                return;
            };
            if self.pattern_next && !matches!(c, '\n' | '\r' | '#') && self.case_pattern() {
                continue;
            }
            match c {
                '#' => {
                    while self.peek(0).is_some_and(|c| c != '\n') {
                        self.pos += 1;
                    }
                }
                '\n' | '\r' => {
                    self.finish(&mut cur);
                    self.pos += 1;
                    self.read_heredocs();
                }
                ';' => {
                    self.finish(&mut cur);
                    // `;;`, `;&`, `;;&` and zsh's `;|` end a `case` item: a pattern comes next.
                    let ends_item = matches!(self.peek(1), Some(';' | '&' | '|'));
                    while self.peek(0).is_some_and(|c| c == ';' || c == '&') {
                        self.pos += 1;
                    }
                    if ends_item && self.cases > 0 {
                        if self.peek(0) == Some('|') {
                            self.pos += 1;
                        }
                        self.pattern_next = true;
                    }
                }
                '&' if self.peek(1) == Some('>') => self.redirect(&mut cur),
                '&' | '|' => {
                    self.finish(&mut cur);
                    while self.peek(0).is_some_and(|c| c == '&' || c == '|') {
                        self.pos += 1;
                    }
                }
                '(' => {
                    self.finish(&mut cur);
                    self.pos += 1;
                    self.list(Some(')'));
                }
                ')' => {
                    self.finish(&mut cur);
                    self.pos += 1;
                    if close == Some(')') {
                        return;
                    }
                }
                '<' | '>' if self.peek(1) == Some('(') => {
                    self.pos += 2;
                    self.list(Some(')'));
                    cur.words.push(Word::dynamic(format!("{c}(…)")));
                }
                '<' | '>' => self.redirect(&mut cur),
                _ if self.starts_with_fd() => self.redirect(&mut cur),
                _ => {
                    let at = self.pos;
                    let word = self.word();
                    // Reserved words are only reserved when written plainly: `'case'` is a program.
                    let plain =
                        |text: &str| self.chars[at..self.pos].iter().copied().eq(text.chars());
                    let (is_case, is_in) = (plain("case"), plain("in"));
                    let began = cur.words.is_empty();
                    self.take_word(word, &mut cur);
                    if began && cur.words.len() == 1 {
                        case_head = is_case && cur.assignments.is_empty();
                    } else if case_head && cur.words.len() == 3 {
                        case_head = false;
                        // `case x in`: what follows is a pattern, not a command.
                        if is_in {
                            self.finish(&mut cur);
                            self.cases += 1;
                            self.pattern_next = true;
                        }
                    }
                }
            }
        }
    }

    /// A `case` item's patterns, up to their `)`: `a|b)`, `(*)`. They're matched, not run, though
    /// a substitution in one runs, and its commands are read as any others. `esac` ends the case.
    /// `false`: what's here isn't a pattern after all, and is read as commands.
    fn case_pattern(&mut self) -> bool {
        self.pattern_next = false;
        let start = self.pos;
        if self.peek(0) == Some('(') {
            self.pos += 1;
            self.skip_blanks();
        }
        loop {
            let at = self.pos;
            let _ = self.word();
            if self.pos == at {
                break;
            }
            if at == start && self.chars[at..self.pos].iter().copied().eq("esac".chars()) {
                self.cases = self.cases.saturating_sub(1);
                return true;
            }
            self.skip_blanks();
            match self.peek(0) {
                Some('|') => {
                    self.pos += 1;
                    self.skip_blanks();
                }
                Some(')') => {
                    self.pos += 1;
                    return true;
                }
                _ => break,
            }
        }
        // Not a pattern: read it again as commands.
        self.pos = start;
        false
    }

    fn take_word(&mut self, word: Word, cur: &mut Part) {
        let bare = word.kind == WordKind::Fixed;
        // `{ a; }` and `function f { a; }`: the brace starts a new command wherever it stands.
        if bare && (word.text == "{" || word.text == "}") {
            self.finish(cur);
            return;
        }
        if cur.words.is_empty() {
            // bash's `time -p gh …`: the flag is time's, and the command comes after it.
            let timed = std::mem::take(&mut self.after_time);
            if timed && bare && word.text.starts_with('-') {
                self.after_time = true;
                return;
            }
            if is_assignment(&word.text) {
                cur.assignments.push(word);
                return;
            }
            if bare && RESERVED.contains(&word.text.as_str()) {
                if word.text == "esac" {
                    self.cases = self.cases.saturating_sub(1);
                }
                self.after_time = word.text == "time";
                return;
            }
            // `for x in a b`, up to its `do`: names and values, no command.
            if bare && (word.text == "for" || word.text == "select") {
                while let Some(c) = self.peek(0) {
                    if c == ';' || c == '\n' {
                        break;
                    }
                    // Quotes and substitutions read whole: `for x in "a;b"`, `for x in $(…)`.
                    if matches!(c, '$' | '`' | '\'' | '"' | '\\') {
                        let _ = self.word();
                        continue;
                    }
                    if c == '(' {
                        // `for ((i = 0; i < 3; i++))`, and zsh's `for x (a b) cmd`, whose command
                        // follows at once: read on from the bracket's end.
                        self.skip_brackets();
                        return;
                    }
                    self.pos += 1;
                }
                return;
            }
        }
        cur.words.push(word);
    }

    /// Past the brackets that open here, and what's between them, quotes and substitutions read
    /// whole: a bracket in quotes (`for x ("(") …`) neither opens nor closes one. One that never
    /// closes leaves the line unread.
    fn skip_brackets(&mut self) {
        let mut depth = 0usize;
        while let Some(c) = self.peek(0) {
            match c {
                '$' | '`' | '\'' | '"' | '\\' => {
                    let _ = self.word();
                    continue;
                }
                '(' => depth += 1,
                ')' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        self.pos += 1;
                        return;
                    }
                }
                _ => {}
            }
            self.pos += 1;
        }
        self.fail("A bracket never closes.");
    }

    fn finish(&mut self, cur: &mut Part) {
        self.after_time = false;
        let done = std::mem::take(cur);
        if !(done.words.is_empty() && done.assignments.is_empty() && done.reads.is_empty()) {
            self.parts.push(done);
        }
    }

    fn skip_blanks(&mut self) {
        while let Some(c) = self.peek(0) {
            if c == ' ' || c == '\t' {
                self.pos += 1;
            } else if c == '\\' && self.peek(1) == Some('\n') {
                self.pos += 2;
            } else {
                break;
            }
        }
    }

    /// `2>` and friends: digits right before a redirect, at a word's start.
    fn starts_with_fd(&self) -> bool {
        let mut i = 0;
        while self.peek(i).is_some_and(|c| c.is_ascii_digit()) {
            i += 1;
        }
        i > 0 && matches!(self.peek(i), Some('<' | '>'))
    }

    fn redirect(&mut self, cur: &mut Part) {
        while self.peek(0).is_some_and(|c| c.is_ascii_digit()) {
            self.pos += 1;
        }
        let mut op = String::new();
        while let Some(c) = self.peek(0).filter(|c| matches!(c, '<' | '>' | '&' | '|')) {
            op.push(c);
            self.pos += 1;
        }
        if op == "<<" {
            let strip = self.peek(0) == Some('-');
            self.pos += usize::from(strip);
            return self.heredoc(strip, cur);
        }
        // `2>&-` closes a descriptor.
        if op.ends_with('&') && self.peek(0) == Some('-') {
            self.pos += 1;
            return;
        }
        self.skip_blanks();
        // `>&2`, `2>&1`: another descriptor, no file.
        let duplicate = op.ends_with('&') && op != "&>";
        let target = self.word();
        let writes_file = op.contains('>')
            && !(duplicate && target.text.chars().all(|c| c.is_ascii_digit()))
            && target.text != "/dev/null";
        if target.text.is_empty() {
            self.fail("A redirect has nowhere to go.");
        }
        cur.writes |= writes_file;
        if op == "<<<" {
            cur.stdin = Some(target);
        } else if op.starts_with('<') && !duplicate {
            cur.reads.push(target);
        }
    }

    fn heredoc(&mut self, strip: bool, cur: &mut Part) {
        self.skip_blanks();
        let start = self.pos;
        let word = self.word();
        let quoted = self.chars[start..self.pos]
            .iter()
            .any(|c| matches!(c, '\'' | '"' | '\\'));
        let slot = self.bodies.len();
        self.bodies.push(None);
        cur.heredoc = Some(slot);
        self.pending.push((word.text, strip, quoted, slot));
    }

    /// The bodies of the here-documents this line opened.
    fn read_heredocs(&mut self) {
        for (delim, strip, quoted, slot) in std::mem::take(&mut self.pending) {
            let mut body = String::new();
            let mut closed = false;
            loop {
                if self.peek(0).is_none() {
                    break;
                }
                let mut line = String::new();
                while let Some(c) = self.peek(0) {
                    self.pos += 1;
                    if c == '\n' {
                        break;
                    }
                    line.push(c);
                }
                let test = if strip {
                    line.trim_start_matches('\t')
                } else {
                    line.as_str()
                };
                if test == delim {
                    closed = true;
                    break;
                }
                body.push_str(&line);
                body.push('\n');
            }
            if !closed {
                self.fail("A here-document never ends.");
            }
            // Unquoted, the shell expands it first, and what it runs is only known then.
            let dynamic = !quoted && (body.contains('$') || body.contains('`'));
            self.bodies[slot] = Some(if dynamic {
                Word::dynamic(body)
            } else {
                Word::fixed(body)
            });
        }
    }

    /// One word, quotes and escapes gone.
    fn word(&mut self) -> Word {
        let start = self.pos;
        let mut text = String::new();
        let mut kind = WordKind::Fixed;
        // Where the first unquoted `[` is in `text`.
        let mut bracket = None;
        // An unquoted glob or brace: the shell makes any number of words of it.
        let mut pattern = false;
        // Where in `text` the first expansion starts and the last ends, and whether one of them
        // may split into several words (unquoted, or `"$@"`).
        let mut first: Option<usize> = None;
        let mut last = 0;
        let mut splits = false;
        let raise = |kind: &mut WordKind, to: WordKind| {
            if *kind != WordKind::Dynamic {
                *kind = to;
            }
        };
        // An expansion read from `at` in `text` to its end now.
        let mut expanded = |text: &str, at: usize, how: Expansion, quoted: bool| -> bool {
            let one = match how {
                Expansion::None => return false,
                Expansion::One => true,
                Expansion::Text => quoted,
                Expansion::Words => false,
            };
            first.get_or_insert(at);
            last = text.len();
            splits |= !one;
            true
        };
        while let Some(c) = self.peek(0) {
            match c {
                ' ' | '\t' | '\n' | '\r' | ';' | '&' | '|' | '(' | ')' | '<' | '>' => break,
                '\\' => match self.peek(1) {
                    Some('\n') => self.pos += 2,
                    Some(next) => {
                        text.push(next);
                        self.pos += 2;
                    }
                    None => {
                        self.fail("A backslash has nothing after it.");
                        self.pos += 1;
                    }
                },
                '\'' => {
                    self.pos += 1;
                    let mut closed = false;
                    while let Some(c) = self.peek(0) {
                        self.pos += 1;
                        if c == '\'' {
                            closed = true;
                            break;
                        }
                        text.push(c);
                    }
                    if !closed {
                        self.fail("A quote never closes.");
                    }
                }
                '"' => {
                    self.pos += 1;
                    let mut closed = false;
                    while let Some(c) = self.peek(0) {
                        match c {
                            '"' => {
                                self.pos += 1;
                                closed = true;
                                break;
                            }
                            '\\' => {
                                match self.peek(1) {
                                    Some('\n') => {}
                                    Some(next @ ('"' | '\\' | '$' | '`')) => text.push(next),
                                    Some(next) => {
                                        text.push('\\');
                                        text.push(next);
                                    }
                                    None => self.fail("A quote never closes."),
                                }
                                self.pos += 2;
                            }
                            '$' => {
                                let at = text.len();
                                let how = self.dollar(&mut text);
                                if expanded(&text, at, how, true) {
                                    kind = WordKind::Dynamic;
                                }
                            }
                            '`' => {
                                let at = text.len();
                                self.backtick(&mut text);
                                expanded(&text, at, Expansion::Text, true);
                                kind = WordKind::Dynamic;
                            }
                            other => {
                                text.push(other);
                                self.pos += 1;
                            }
                        }
                    }
                    if !closed {
                        self.fail("A quote never closes.");
                    }
                }
                '$' => {
                    let at = text.len();
                    let how = self.dollar(&mut text);
                    if expanded(&text, at, how, false) {
                        kind = WordKind::Dynamic;
                    }
                }
                '`' => {
                    let at = text.len();
                    self.backtick(&mut text);
                    expanded(&text, at, Expansion::Text, false);
                    kind = WordKind::Dynamic;
                }
                '*' | '?' => {
                    raise(&mut kind, WordKind::Glob);
                    pattern = true;
                    text.push(c);
                    self.pos += 1;
                }
                // Whether it opens a pattern is known at the word's end.
                '[' => {
                    bracket.get_or_insert(text.len());
                    text.push(c);
                    self.pos += 1;
                }
                '{' if self.is_brace_expansion() => {
                    raise(&mut kind, WordKind::Glob);
                    pattern = true;
                    text.push(c);
                    self.pos += 1;
                }
                other => {
                    text.push(other);
                    self.pos += 1;
                }
            }
        }
        // A `[` is a pattern only with a `]` after it in the word (`g[h]` can be `gh`); a lone `[`
        // or `[[` is the test command, and `a[` is text. A quoted or escaped `]` counts too, which
        // bash wouldn't: on the safe side.
        if bracket.is_some_and(|at| text[at + 1..].contains(']')) {
            raise(&mut kind, WordKind::Glob);
            pattern = true;
        }
        let written = &self.chars[start..self.pos];
        let raw = written
            .contains(&'\\')
            .then(|| written.iter().collect::<String>());
        // Every expansion in double quotes, and no pattern: one word, whatever it holds.
        let one_word = match first {
            Some(at) if kind == WordKind::Dynamic && !splits && !pattern => Some(Around {
                before: text[..at].to_string(),
                after: text[last..].to_string(),
            }),
            _ => None,
        };
        Word {
            text,
            kind,
            raw,
            one_word,
            filled_in: false,
        }
    }

    /// `{a,b}` or `{1..3}`: the shell makes words of it. (`{` alone is just a brace.) What's
    /// quoted or escaped inside is text: it doesn't end the word (`{rm,"x y"}` is `rm` and
    /// `x y`), and a comma or brace there doesn't count (`{a\,b}` is just text).
    fn is_brace_expansion(&self) -> bool {
        let mut i = 1;
        let mut found = false;
        while let Some(c) = self.peek(i) {
            match c {
                '}' => return found,
                ',' => found = true,
                '.' if self.peek(i + 1) == Some('.') => found = true,
                ' ' | '\t' | '\n' | ';' | '|' | '&' => return false,
                '\\' => i += 1,
                '\'' => {
                    i += 1;
                    while self.peek(i).is_some_and(|c| c != '\'') {
                        i += 1;
                    }
                }
                '"' => {
                    i += 1;
                    while let Some(c) = self.peek(i).filter(|c| *c != '"') {
                        if c == '\\' {
                            i += 1;
                        }
                        i += 1;
                    }
                }
                _ => {}
            }
            i += 1;
        }
        false
    }

    /// `$…` at the cursor. Commands inside become parts; what it stands for, if anything.
    fn dollar(&mut self, text: &mut String) -> Expansion {
        match self.peek(1) {
            Some('(') if self.peek(2) == Some('(') => {
                // Arithmetic, which can hold substitutions of its own.
                self.pos += 3;
                text.push_str("$((…))");
                let mut depth = 2;
                while let Some(c) = self.peek(0) {
                    match c {
                        '$' if self.peek(1) == Some('(') => {
                            let mut inner = String::new();
                            self.dollar(&mut inner);
                            continue;
                        }
                        '`' => {
                            let mut inner = String::new();
                            self.backtick(&mut inner);
                            continue;
                        }
                        '(' => depth += 1,
                        ')' => {
                            depth -= 1;
                            if depth == 0 {
                                self.pos += 1;
                                return Expansion::Text;
                            }
                        }
                        _ => {}
                    }
                    self.pos += 1;
                }
                self.fail("A bracket never closes.");
                Expansion::Text
            }
            Some('(') => {
                self.pos += 2;
                text.push_str("$(…)");
                self.list(Some(')'));
                Expansion::Text
            }
            Some('{') => {
                self.pos += 1;
                text.push_str("${…}");
                let inside = self.braced();
                // `"${a[@]}"`, `"${@:2}"` and `"${!a@}"` are several words in quotes too, and so
                // are zsh's flags and modifiers: `${(f)x}`, `${=x}`, `${~x}`, `${^x}`.
                let several = inside.contains('@') || inside.starts_with(['(', '=', '~', '^']);
                if several {
                    Expansion::Words
                } else {
                    Expansion::Text
                }
            }
            // `$'\x72m'` spells any text at all, so it reads as unknown.
            Some('\'') => {
                self.pos += 2;
                text.push_str("$'…'");
                let mut closed = false;
                while let Some(c) = self.peek(0) {
                    self.pos += 1;
                    if c == '\\' {
                        self.pos += 1;
                    } else if c == '\'' {
                        closed = true;
                        break;
                    }
                }
                if !closed {
                    self.fail("A quote never closes.");
                }
                Expansion::One
            }
            Some('"') => {
                self.pos += 1;
                Expansion::One
            }
            // zsh's `$=x` (split), `$~x` (a pattern) and `$^x`: x's value, as several words.
            Some('=' | '~' | '^')
                if self.peek(2).is_some_and(|c| {
                    c.is_alphanumeric() || matches!(c, '_' | '{' | '=' | '~' | '^')
                }) =>
            {
                text.push('$');
                self.pos += 1;
                while let Some(op) = self.peek(0).filter(|c| matches!(c, '=' | '~' | '^')) {
                    text.push(op);
                    self.pos += 1;
                }
                if self.peek(0) == Some('{') {
                    text.push_str("{…}");
                    self.braced();
                } else {
                    while let Some(c) = self.peek(0).filter(|c| c.is_alphanumeric() || *c == '_') {
                        text.push(c);
                        self.pos += 1;
                    }
                }
                Expansion::Words
            }
            Some(c) if c.is_alphanumeric() || c == '_' => {
                text.push('$');
                self.pos += 1;
                while let Some(c) = self.peek(0).filter(|c| c.is_alphanumeric() || *c == '_') {
                    text.push(c);
                    self.pos += 1;
                }
                // zsh reads `$a[@]` as a's words and `$a:h` as a changed, in quotes too.
                let zsh = match self.peek(0) {
                    Some('[') => true,
                    Some(':') => self.peek(1).is_some_and(|c| c.is_ascii_alphabetic()),
                    _ => false,
                };
                if zsh {
                    Expansion::Words
                } else {
                    Expansion::Text
                }
            }
            Some('@') => {
                text.push_str("$@");
                self.pos += 2;
                Expansion::Words
            }
            Some('?' | '$' | '!' | '#' | '*' | '-') => {
                text.push('$');
                text.push(self.peek(1).unwrap_or('$'));
                self.pos += 2;
                Expansion::Text
            }
            // A lone dollar is a dollar.
            _ => {
                text.push('$');
                self.pos += 1;
                Expansion::None
            }
        }
    }

    /// `{…}` at the cursor, past its closing brace, substitutions inside read: what's between.
    fn braced(&mut self) -> String {
        self.pos += 1;
        let start = self.pos;
        let mut depth = 1;
        while let Some(c) = self.peek(0) {
            match c {
                '$' if self.peek(1) == Some('(') => {
                    let mut inner = String::new();
                    self.dollar(&mut inner);
                    continue;
                }
                '`' => {
                    let mut inner = String::new();
                    self.backtick(&mut inner);
                    continue;
                }
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        let inside = self.chars[start..self.pos].iter().collect();
                        self.pos += 1;
                        return inside;
                    }
                }
                _ => {}
            }
            self.pos += 1;
        }
        self.fail("A bracket never closes.");
        self.chars[start..].iter().collect()
    }

    /// `` `…` `` at the cursor: its commands become parts.
    fn backtick(&mut self, text: &mut String) {
        self.pos += 1;
        text.push_str("`…`");
        let mut inner = String::new();
        let mut closed = false;
        while let Some(c) = self.peek(0) {
            self.pos += 1;
            match c {
                '`' => {
                    closed = true;
                    break;
                }
                '\\' => {
                    if let Some(next) = self.peek(0) {
                        if !matches!(next, '`' | '\\' | '$') {
                            inner.push('\\');
                        }
                        inner.push(next);
                        self.pos += 1;
                    }
                }
                other => inner.push(other),
            }
        }
        if !closed {
            self.fail("A backtick never closes.");
        }
        if self.depth >= MAX_DEPTH {
            self.fail("It nests commands too deeply to follow.");
            return;
        }
        let (parts, opaque) = read_all(&inner, self.depth + 1);
        if let Some(why) = opaque {
            self.fail(why);
        }
        self.parts.extend(parts);
    }
}

pub(super) fn is_assignment(word: &str) -> bool {
    let Some((name, _)) = word.split_once('=') else {
        return false;
    };
    let name = name.strip_suffix('+').unwrap_or(name);
    !name.is_empty()
        && !name.starts_with(|c: char| c.is_ascii_digit())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Programs that run the command they're given.
pub(super) const WRAPPERS: &[&str] = &[
    "sudo",
    "doas",
    "env",
    "command",
    "builtin",
    "exec",
    "nohup",
    "nice",
    "ionice",
    "timeout",
    "gtimeout",
    "stdbuf",
    "setsid",
    "caffeinate",
    "watch",
    "xargs",
    "parallel",
    "flock",
    "unbuffer",
    "chronic",
    "busybox",
    "toybox",
    "ssh",
    "rsh",
    "su",
    "arch",
    "time",
    "lockf",
    // zsh's precommand modifiers, and its `repeat 3 cmd`.
    "noglob",
    "nocorrect",
    "-",
    "repeat",
];

/// Wrappers that can run a string as a command line (`sudo -s`, `env -S`, `flock -c`, `su -c`):
/// a string among their words may be one.
const RUNS_STRINGS: &[&str] = &[
    "sudo", "doas", "env", "flock", "chronic", "unbuffer", "busybox", "toybox", "su",
];

/// Wrappers that join the words of what they run into one line for a shell: `ssh host gh
/// "pr merge" 1` runs `gh pr merge 1`.
pub(super) const JOINERS: &[&str] = &["ssh", "rsh", "watch", "parallel"];

/// Programs that never run what they're given: a word after one of them is its data. After a
/// program Trek doesn't know, a word may be a command it runs (`op run -- env -S '${X}'`).
const RUNS_NOTHING: &[&str] = &[
    "echo", "printf", "grep", "egrep", "fgrep", "rg", "ag", "jq", "yq", "cat", "head", "tail",
    "wc", "cut", "tr", "ls", "base64",
];

/// Whether the wrapper `name` may run a string among its words as a command line.
pub(super) fn runs_strings(name: &str) -> bool {
    RUNS_STRINGS.contains(&name) || JOINERS.contains(&name)
}

/// Wrappers that take no flags of their own, only `--`: their first word is the command.
pub(super) const NO_FLAGS: &[&str] = &["nohup", "builtin", "noglob", "nocorrect", "-", "repeat"];

/// How many words a wrapper takes before the command it runs: `timeout 5`, `ssh host`.
pub(super) fn wrapper_operands(name: &str) -> usize {
    match name {
        "timeout" | "gtimeout" | "flock" | "lockf" | "ssh" | "rsh" | "su" | "repeat" => 1,
        _ => 0,
    }
}

const SHELLS: &[&str] = &[
    "sh", "bash", "zsh", "dash", "ksh", "ash", "fish", "csh", "tcsh",
];

/// Programs that take code in a flag, and the flags.
const INTERPRETERS: &[(&str, &[&str])] = &[
    ("python", &["-c"]),
    ("python2", &["-c"]),
    ("python3", &["-c"]),
    ("node", &["-e", "-p", "--eval", "--print"]),
    ("deno", &["eval"]),
    ("bun", &["-e", "--eval"]),
    ("perl", &["-e", "-E"]),
    ("ruby", &["-e"]),
    ("php", &["-r"]),
    ("lua", &["-e"]),
    ("osascript", &["-e"]),
    ("tclsh", &["-c"]),
];

/// Add `part` to `out`, with the commands it runs inside it.
fn follow(mut part: Part, out: &mut Line, depth: usize) {
    let Some(name) = part.program() else {
        out.parts.push(part);
        return;
    };
    // `"$HOME/bin/sh"` is a shell as much as `sh` is.
    if !part.words[0].names_program() {
        out.parts.push(part);
        return;
    }
    // A string's commands: they run, or (`guessed`) only might.
    let nested = |text: &str, out: &mut Line, guessed: bool| {
        out.absorb(parse_at(text, depth + 1), guessed);
    };
    let as_opaque = |why: &'static str, out: &mut Line| out.not_read(why, false);
    if SHELLS.contains(&name.as_str()) {
        follow_shell(part, out, depth);
        return;
    }
    match name.as_str() {
        "eval" => {
            if part.words[1..].iter().any(|w| w.kind == WordKind::Dynamic) {
                as_opaque("It runs text only known when it runs.", out);
            } else {
                let text = join(&part.words[1..]);
                nested(&text, out, false);
            }
            part.transparent = true;
        }
        "cmd" => {
            // `//c` is how Git Bash users write `/c` (its path conversion would turn `/c` into
            // `C:/`).
            let at = part.words[1..].iter().position(|w| {
                let flag = w.text.to_ascii_lowercase();
                matches!(flag.trim_start_matches('/'), "c" | "k" | "r") && flag.starts_with('/')
            });
            match at {
                Some(at)
                    if part.words[at + 2..]
                        .iter()
                        .all(|w| w.kind == WordKind::Fixed) =>
                {
                    // What follows is read as cmd.exe reads it: `cmd /c d^el x` runs `del`.
                    let text = join(&part.words[at + 2..]);
                    out.absorb(parse_cmd_at(&text, depth + 1), false);
                    part.transparent = true;
                }
                _ => as_opaque("It runs text only known when it runs.", out),
            }
        }
        "powershell" | "pwsh" => {
            let flag = |w: &Word| w.text.to_ascii_lowercase();
            let code = part.words[1..].iter().position(|w| {
                let f = flag(w);
                f.len() > 1 && f.starts_with('-') && "-command".starts_with(&f)
            });
            let encoded = part.words[1..].iter().any(|w| {
                let f = flag(w);
                f.len() > 2 && f.starts_with("-e") && "-encodedcommand".starts_with(&f)
            });
            let file = part.words[1..].iter().any(|w| {
                let f = flag(w);
                f.len() > 1 && f.starts_with('-') && "-file".starts_with(&f)
            });
            if encoded {
                as_opaque("Its command is encoded.", out);
            } else if let Some(at) = code {
                if part.words[at + 2..]
                    .iter()
                    .all(|w| w.kind == WordKind::Fixed)
                {
                    let text = join(&part.words[at + 2..]);
                    nested(&text, out, false);
                    part.transparent = true;
                } else {
                    as_opaque("It runs text only known when it runs.", out);
                }
            } else if !file && part.words.len() == 1 {
                as_opaque("It reads its commands from somewhere Trek can't see.", out);
            }
        }
        "find" => {
            let mut i = 1;
            while i < part.words.len() {
                if matches!(
                    part.words[i].text.as_str(),
                    "-exec" | "-execdir" | "-ok" | "-okdir"
                ) {
                    let end = part.words[i + 1..]
                        .iter()
                        .position(|w| w.text == ";" || w.text == "+")
                        .map_or(part.words.len(), |e| e + i + 1);
                    let mut words = part.words[i + 1..end].to_vec();
                    // `{}` is each file found: any name at all.
                    for word in &mut words {
                        word.filled_in |= word.text.contains("{}");
                    }
                    let inner = Part {
                        words,
                        ..Part::default()
                    };
                    follow(inner, out, depth + 1);
                    i = end;
                }
                i += 1;
            }
        }
        "fd" | "fdfind" => {
            let at = part.words[1..]
                .iter()
                .position(|w| matches!(w.text.as_str(), "-x" | "-X" | "--exec" | "--exec-batch"));
            if let Some(at) = at {
                let mut words = part.words[at + 2..].to_vec();
                // `{}`, `{/}`, `{.}`…: each file found. With none, fd puts it last.
                let mut placeholder = false;
                for word in &mut words {
                    if word.text.contains('{') && word.text.contains('}') {
                        word.filled_in = true;
                        placeholder = true;
                    }
                }
                let inner = Part {
                    words,
                    more_from_input: !placeholder,
                    ..Part::default()
                };
                follow(inner, out, depth + 1);
            }
        }
        "git" => {
            // `git -c alias.x='!rm y' x` and `-c core.sshCommand=…`: a value can be a command.
            let values: Vec<&str> = part
                .words
                .iter()
                .zip(part.words.iter().skip(1))
                .filter(|(flag, _)| flag.text == "-c")
                .map(|(_, value)| value.text.as_str())
                .collect();
            if !values.is_empty() {
                part.code = Some(values.join("\n"));
            }
        }
        "alias" => {
            let values: Vec<String> = part.words[1..]
                .iter()
                .filter_map(|w| w.text.split_once('=').map(|(_, v)| v.to_string()))
                .collect();
            for value in values {
                nested(&value, out, false);
            }
        }
        "trap" => {
            if let Some(code) = part.words.get(1) {
                if code.kind == WordKind::Fixed {
                    let text = code.text.clone();
                    nested(&text, out, false);
                } else {
                    as_opaque("It runs text only known when it runs.", out);
                }
            }
        }
        "awk" | "gawk" | "nawk" | "mawk" => {
            // Its first plain word is its program, and `system()` runs commands from it.
            part.code = part.words[1..]
                .iter()
                .find(|w| !w.text.starts_with('-'))
                .map(|w| w.text.clone());
        }
        other => {
            let interpreter = INTERPRETERS
                .iter()
                .find(|(n, _)| *n == other || (*n == "python" && other.starts_with("python")));
            // `command -v rm` only asks where `rm` is.
            let asks_only = other == "command"
                && part
                    .words
                    .get(1)
                    .is_some_and(|w| w.text == "-v" || w.text == "-V");
            if let Some((_, flags)) = interpreter {
                follow_interpreter(&mut part, flags, out, false);
            } else if WRAPPERS.contains(&other) && !asks_only {
                part.wraps_from = Some(1);
                match other {
                    "xargs" => fill_xargs(&mut part),
                    "parallel" => fill_parallel(&mut part),
                    _ => {}
                }
                // A wrapped shell's string, or `watch 'rm x'`: what it runs is in one word. A
                // string runs only under a wrapper that runs strings, or a program among its
                // words that may, and only among that wrapper's own words (`sudo -s '…'`, `env
                // -S '…'`): under `timeout 30 gh api x --jq '.a | .b'` or `sudo gh api x --jq
                // '.a | .b'` it's only gh's argument, read as commands just in case.
                // Where this wrapper, or one it surely wraps, may run its command and strings
                // (`sudo -s '…'`); and how far a string may still run under a word that only
                // names such a wrapper (`nice foo sudo -s 'a; b'`, `rg -n sudo -g '*.rs'`).
                let (sure_starts, sure_to) = super::wrapped(&part.words, &[0]);
                let runs_to = super::string_reach(&part.words);
                // Whether the word at `at` is surely the data of a program that runs nothing:
                // the nearest place before it where a command surely starts holds one (`timeout
                // 5 printf %s env '$x'`), not a program Trek doesn't know (`op run -- env …`).
                let only_data = |at: usize| {
                    sure_starts.range(1..at).next_back().is_some_and(|&s| {
                        part.words[s].kind == WordKind::Fixed
                            && RUNS_NOTHING.contains(&program_name(&part.words[s].text).as_str())
                    })
                };
                let tail = part.words[1..].to_vec();
                for start in 0..tail.len() {
                    let word = &tail[start];
                    let name = program_name(&word.text);
                    let runs_strings = runs_to.is_some_and(|to| start < to);
                    // Where it may run, a string needs no space to be a command line: `su -c
                    // '$X'`, `op run -- env -S '${X}'`. As data, it's read as before.
                    let line_in_it: &[char] = if sure_to.is_some_and(|to| start < to)
                        || (runs_strings && !only_data(start + 1))
                    {
                        &[
                            ' ', '\t', '\n', ';', '|', '&', '$', '`', '(', ')', '<', '>', '\'',
                            '"', '\\', '*', '?', '[', '{',
                        ]
                    } else {
                        &[' ', '\t', '\n', ';', '|', '&']
                    };
                    if SHELLS.contains(&name.as_str()) || name == "eval" {
                        let inner = Part {
                            words: tail[start..].to_vec(),
                            stdin: part.stdin.clone(),
                            ..Part::default()
                        };
                        follow(inner, out, depth + 1);
                        break;
                    }
                    // `timeout 30 python3 -c '…'`: the code is this part's to look in. Where the
                    // name is only another program's data (`timeout 5 printf %s python3 -c
                    // "$x"`), code Trek can't read may not run at all.
                    let interpreter = INTERPRETERS.iter().find(|(n, _)| {
                        *n == name || (*n == "python" && name.starts_with("python"))
                    });
                    if let Some((_, flags)) = interpreter.filter(|_| word.names_program()) {
                        let mut inner = Part {
                            words: tail[start..].to_vec(),
                            stdin: part.stdin.clone(),
                            ..Part::default()
                        };
                        let guessed = !sure_starts.contains(&(start + 1)) && only_data(start + 1);
                        follow_interpreter(&mut inner, flags, out, guessed);
                        if let Some(code) = inner.code {
                            part.code = Some(match part.code.take() {
                                Some(earlier) => format!("{earlier}\n{code}"),
                                None => code,
                            });
                        }
                    }
                    if word.kind == WordKind::Fixed && word.text.contains(line_in_it) {
                        nested(&word.text.clone(), out, !runs_strings);
                        // A flag's value written onto it: `env -S'…'`, `--split-string=…`.
                        let value = match word.text.strip_prefix("--") {
                            Some(long) => long.split_once('=').map(|(_, v)| v),
                            None => word.text.strip_prefix('-').and_then(|f| f.get(1..)),
                        };
                        if let Some(value) = value.filter(|v| !v.is_empty()) {
                            nested(value, out, !runs_strings);
                        }
                    }
                }
            }
        }
    }
    out.parts.push(part);
}

/// `sh -c '…'` is what's in the string; `sh` fed from a pipe could be anything; `sh x.sh` is a
/// program like any other.
fn follow_shell(mut part: Part, out: &mut Line, depth: usize) {
    let mut script = None;
    let mut simple = true;
    let mut i = 1;
    let mut from_stdin = false;
    let mut code_at = None;
    while i < part.words.len() {
        let w = &part.words[i].text;
        if w == "--" {
            script = part.words.get(i + 1).map(|_| i + 1);
            break;
        }
        if w.starts_with("--") || w == "-" {
            simple = false;
            if w == "-" {
                from_stdin = true;
            }
            i += 1;
            continue;
        }
        if let Some(cluster) = w.strip_prefix('-').or_else(|| w.strip_prefix('+')) {
            if w.starts_with('-') && cluster.contains('c') {
                code_at = Some(i + 1);
                simple &= cluster.chars().all(|c| "cleiux".contains(c));
                break;
            }
            if cluster.contains('s') {
                from_stdin = true;
            }
            // These take a value of their own.
            if cluster.ends_with(['o', 'O']) {
                i += 1;
            }
            simple = false;
            i += 1;
            continue;
        }
        script = Some(i);
        break;
    }
    let run = |text: &str, out: &mut Line| out.absorb(parse_at(text, depth + 1), false);
    if let Some(at) = code_at {
        match part.words.get(at) {
            Some(code) if code.kind == WordKind::Fixed => {
                let text = code.text.clone();
                run(&text, out);
                part.transparent = simple;
            }
            Some(_) => out.not_read("It runs text only known when it runs.", false),
            None => out.not_read(
                "It reads its commands from somewhere Trek can't see.",
                false,
            ),
        }
    } else if script.is_none() || from_stdin {
        match &part.stdin {
            Some(body) if body.kind == WordKind::Fixed => {
                let text = body.text.clone();
                run(&text, out);
            }
            _ => out.not_read(
                "It reads its commands from somewhere Trek can't see.",
                false,
            ),
        }
    }
    out.parts.push(part);
}

/// `python -c '…'`: code a deny can look in, and an opaque line if it's only known when it runs
/// (`guessed`: if this may not be the interpreter running at all).
fn follow_interpreter(part: &mut Part, flags: &[&str], out: &mut Line, guessed: bool) {
    let code = part
        .words
        .iter()
        .position(|w| flags.contains(&w.text.as_str()))
        .and_then(|at| part.words.get(at + 1))
        .or(part.stdin.as_ref());
    if let Some(code) = code {
        if code.kind == WordKind::Fixed {
            part.code = Some(code.text.clone());
        } else {
            out.not_read("It runs text only known when it runs.", guessed);
        }
    }
}

/// xargs puts the words it reads where its replace string is (`-I{}`), or else after the
/// command's own.
fn fill_xargs(part: &mut Part) {
    let (replaces, only_there) = xargs_flags(&part.words);
    part.more_from_input = !only_there;
    for (replace, from) in replaces {
        for word in part.words.iter_mut().skip(from) {
            // A replace string only known when it runs (`-I "$R"`) could be in any word.
            word.filled_in |= replace.as_deref().is_none_or(|r| word.text.contains(r));
        }
    }
}

/// xargs's own flags, read as GNU and BSD xargs read them, up to its command: the replace strings
/// they set (`-I{}`, `-J %`, `-0rtI%`, `-i`, `--replace=%`), each with the word after it (`None`:
/// only known when it runs), and whether what it reads surely goes only there. A count (`-n`,
/// `-L`, `-l`, `--max-args`, `--max-lines`) has GNU xargs add it at the end again. A flag it
/// doesn't know could take the next word or not: past one nothing is sure, and the search for
/// replace strings goes on as if the next word were its value. A word only known when it runs
/// may be a flag that sets one.
fn xargs_flags(words: &[Word]) -> (Vec<(Option<String>, usize)>, bool) {
    // Short flags that take a value, written on them or as the next word; that may carry one
    // written on them; that take none.
    const VALUE: &str = "adEIJLnPRSs";
    const MAYBE_VALUE: &str = "eil";
    const NONE: &str = "0oprtx";
    const COUNTS: &str = "nLl";
    let mut replaces = vec![];
    let mut sure = true;
    // The word at `i` may be the value of a flag it doesn't know.
    let mut maybe_value = false;
    let mut i = 1;
    while let Some(word) = words.get(i) {
        let text = word.text.as_str();
        let after_unknown = std::mem::take(&mut maybe_value);
        if word.kind != WordKind::Fixed {
            // A flag, a flag's value or the command: only known when it runs.
            sure = false;
            maybe_value = true;
            replaces.push((None, i + 1));
        } else if text == "--" {
            break;
        } else if let Some(long) = text.strip_prefix("--") {
            let (name, value) = match long.split_once('=') {
                Some((name, value)) => (name, Some(value)),
                None => (long, None),
            };
            match name {
                "replace" => replaces.push((Some(value.unwrap_or("{}").to_string()), i + 1)),
                "max-args" | "max-lines" => sure = false,
                "null" | "verbose" | "interactive" | "exit" | "no-run-if-empty" | "open-tty"
                | "show-limits" | "eof" => {}
                "arg-file" | "delimiter" | "max-procs" | "max-chars" | "process-slot-var" => {
                    i += usize::from(value.is_none());
                }
                _ => {
                    sure = false;
                    maybe_value = value.is_none();
                }
            }
        } else if let Some(cluster) = text.strip_prefix('-').filter(|c| !c.is_empty()) {
            for (at, letter) in cluster.char_indices() {
                let rest = &cluster[at + letter.len_utf8()..];
                if VALUE.contains(letter) || MAYBE_VALUE.contains(letter) {
                    sure &= !COUNTS.contains(letter);
                    let next = VALUE.contains(letter) && rest.is_empty();
                    let value = if next {
                        // The next word, as written, or `None` if it's only known when it runs.
                        words
                            .get(i + 1)
                            .map(|w| (w.kind == WordKind::Fixed).then_some(w.text.as_str()))
                    } else {
                        Some(Some(rest))
                    };
                    let value = match (letter, value) {
                        ('i', Some(Some(""))) => Some(Some("{}")),
                        ('I' | 'J' | 'i', value) => value,
                        _ => None,
                    };
                    if let Some(value) = value {
                        if value.is_none() {
                            sure = false;
                        }
                        replaces.push((value.map(str::to_string), i + 1 + usize::from(next)));
                    }
                    i += usize::from(next);
                    break;
                }
                if !NONE.contains(letter) {
                    // It may take the rest of the word, or the next one.
                    sure = false;
                    maybe_value = true;
                }
            }
        } else if !after_unknown {
            // The command's first word (or `-`, which no xargs reads as a flag).
            sure &= text != "-";
            break;
        }
        i += 1;
    }
    replaces.retain(|(replace, _)| replace.as_deref() != Some(""));
    let only_there = sure && !replaces.is_empty();
    (replaces, only_there)
}

/// GNU parallel puts its inputs (from `:::` on, or read) where `{}`, `{.}`… are, or else last.
fn fill_parallel(part: &mut Part) {
    part.more_from_input = true;
    let mut inputs = false;
    for word in part.words.iter_mut().skip(1) {
        inputs |= matches!(word.text.as_str(), ":::" | "::::" | ":::+" | "::::+");
        word.filled_in |= inputs || (word.text.contains('{') && word.text.contains('}'));
    }
}

fn join(words: &[Word]) -> String {
    words
        .iter()
        .map(|w| w.text.as_str())
        .collect::<Vec<_>>()
        .join(" ")
}
