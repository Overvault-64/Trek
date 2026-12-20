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

    /// Whether all its text is known before it runs: written plainly, and not filled in by
    /// another program (`sh -c {}` under `find -exec` runs each path found as code).
    pub(super) fn known(&self) -> bool {
        self.kind == WordKind::Fixed && !self.filled_in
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
    /// Something in it evaluates text a variable holds (arithmetic, `${!x}`, `${x@P}`), so a
    /// `$(…)` written in quotes may run: `x='a[$(rm y)]'; (( x ))` runs `rm y`.
    evals: bool,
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
        self.evals |= inner.evals;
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
    let mut out = with_held_code(parse_at(line, 0));
    if out.parts.iter().any(sets_glob_subst) {
        out.not_read(HELD_PATTERN, false);
    }
    out
}

/// Why a line that may expand a variable's value as a pattern can't be read: a glob qualifier in
/// it runs code (`q='*(e:…:)'; print $~q`).
const HELD_PATTERN: &str = "It may expand a pattern held in a variable, and zsh runs code in one.";

/// Whether `part` turns on zsh's `GLOB_SUBST`, which reads every variable's value as a pattern:
/// `setopt globsubst`, `set -o GLOB_SUBST`, `zsh -o globsubst`, and `emulate sh` or `ksh`, which
/// set it too.
fn sets_glob_subst(part: &Part) -> bool {
    let at = part
        .words
        .iter()
        .position(|w| {
            !(w.kind == WordKind::Fixed && matches!(w.text.as_str(), "builtin" | "command"))
        })
        .unwrap_or(part.words.len());
    let Some(program) = part.words.get(at).filter(|w| w.kind == WordKind::Fixed) else {
        return false;
    };
    let rest = &part.words[at + 1..];
    let names_it = |w: &Word| {
        let text = w.text.to_lowercase().replace('_', "");
        w.kind == WordKind::Fixed && (text.contains("globsubst") || text == "--emulate")
    };
    match program_name(&program.text).as_str() {
        "emulate" => true,
        // An option only known when it runs (`setopt "$o"`) may be it.
        "setopt" | "unsetopt" => rest
            .iter()
            .any(|w| w.kind != WordKind::Fixed || names_it(w)),
        // Their options, up to `--` or the first operand: `set -- GLOB_SUBST` only sets `$1`.
        "set" | "zsh" => {
            let mut i = 0;
            while let Some(word) = rest.get(i) {
                let text = word.text.as_str();
                let option = text.starts_with(['-', '+']) && !matches!(text, "--" | "-");
                if word.kind != WordKind::Fixed || !option {
                    return false;
                }
                if names_it(word) {
                    return true;
                }
                if matches!(text, "-o" | "+o") {
                    if rest
                        .get(i + 1)
                        .is_some_and(|v| v.kind != WordKind::Fixed || names_it(v))
                    {
                        return true;
                    }
                    i += 1;
                }
                i += 1;
            }
            false
        }
        _ => false,
    }
}

/// Whether a `${…}` holding `inside` reads the value as a pattern: `${~x}`, after zsh's other
/// prefixes too (`${=~x}`), or with a `~` among its flags (`${(~)x}`).
fn braced_pattern(inside: &str) -> bool {
    let mut rest = inside;
    loop {
        if let Some(flags) = rest.strip_prefix('(') {
            match flags.split_once(')') {
                Some((flags, after)) => {
                    if flags.contains('~') {
                        return true;
                    }
                    rest = after;
                }
                None => return false,
            }
            continue;
        }
        match rest.chars().next() {
            Some('~') => return true,
            Some(c @ ('=' | '^' | '+')) => rest = &rest[c.len_utf8()..],
            _ => return false,
        }
    }
}

/// A command line as cmd.exe reads it: what `cmd /c` runs, and a line Trek runs in cmd.exe (its
/// own agent, on a PC without Git Bash). Its commands are followed as any line's are.
pub fn parse_cmd(line: &str) -> Line {
    with_held_code(parse_cmd_at(line, 0))
}

/// Builtins that evaluate text a variable holds, as arithmetic or as a name with a subscript
/// (`declare -i x='a[$(…)]'`, `read 'a[$(…)]'`, `[[ x -eq 1 ]]`), where a `$(…)` runs. `test`
/// and `[` take only numbers, in bash and zsh alike; `printf` only with `-v`.
const EVALUATORS: &[&str] = &[
    "let",
    "declare",
    "typeset",
    "local",
    "readonly",
    "export",
    "integer",
    "float",
    "unset",
    "read",
    "mapfile",
    "readarray",
    "printf",
    "getopts",
    "wait",
    "[[",
];

/// The line, with the commands it would run from text it holds in quotes when something on it
/// evaluates that text: arithmetic reads a variable's value as an expression, and a subscript in
/// it runs its `$(…)` (`x='a[$(gh pr merge 1)]'; (( x ))`), and so do `${!x}`, `${x@P}`, zsh's
/// `${(e)x}`, builtins that take a name with a subscript, and xtrace's `PS4`. (`a[x]=1` does too,
/// but Trek reads such a word as a command whose name is a pattern, which it can't tell.)
fn with_held_code(mut line: Line) -> Line {
    let named = |part: &Part| {
        evaluates(&part.words)
            || part.assignments.iter().chain(part.words.iter()).any(|w| {
                ["PS0=", "PS1=", "PS2=", "PS3=", "PS4="]
                    .iter()
                    .any(|p| w.text.starts_with(p))
            })
    };
    if !(line.evals || line.parts.iter().any(named)) {
        return line;
    }
    let texts: Vec<String> = line
        .parts
        .iter()
        .flat_map(|p| {
            p.assignments
                .iter()
                .chain(p.words.iter())
                .chain(p.reads.iter())
                .chain(p.stdin.iter())
        })
        .filter(|w| w.text.contains("$(") || w.text.contains('`'))
        .map(|w| w.text.clone())
        .collect();
    for text in texts {
        let held = substituted(&text);
        line.absorb(held, false);
    }
    line
}

/// Whether `words` run a builtin of [`EVALUATORS`]: in the command's place, maybe after
/// `builtin` or `command`, and for `printf` only with `-v`.
fn evaluates(words: &[Word]) -> bool {
    let at = words
        .iter()
        .position(|w| {
            !(w.kind == WordKind::Fixed && matches!(w.text.as_str(), "builtin" | "command"))
        })
        .unwrap_or(words.len());
    words.get(at).is_some_and(|w| {
        w.kind == WordKind::Fixed
            && EVALUATORS.contains(&w.text.as_str())
            && (w.text != "printf" || words[at + 1..].iter().any(|w| w.text.starts_with("-v")))
    })
}

/// The commands that the substitutions written in `text` run when the shell expands it again.
/// Text that isn't whole code (an unclosed `$(`) is just text: only a reason Trek can't read it
/// other than that counts.
fn substituted(text: &str) -> Line {
    const SYNTAX: &[&str] = &[
        "A bracket never closes.",
        "A quote never closes.",
        "A backtick never closes.",
        "A backslash has nothing after it.",
        "A here-document never ends.",
    ];
    let chars: Vec<char> = text.chars().collect();
    let mut p = Parser::new(&chars, 1);
    while let Some(c) = p.peek(0) {
        let mut ignored = String::new();
        match c {
            '$' => {
                let _ = p.dollar(&mut ignored);
            }
            '`' => p.backtick(&mut ignored),
            _ => p.pos += 1,
        }
    }
    let mut out = Line::default();
    if let Some(why) = p.opaque.filter(|why| !SYNTAX.contains(why)) {
        out.not_read(why, false);
    }
    for part in std::mem::take(&mut p.parts) {
        follow(part, &mut out, 1);
    }
    out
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
    let (parts, opaque, evals) = read_all(line, depth);
    if let Some(why) = opaque {
        out.not_read(why, false);
    }
    out.evals = evals;
    for part in parts {
        follow(part, &mut out, depth);
    }
    out
}

/// A line's simple commands, as written (what they run inside them is `follow`'s), and whether
/// something in it evaluates text a variable holds (see [`Line::evals`]).
fn read_all(line: &str, depth: usize) -> (Vec<Part>, Option<&'static str>, bool) {
    let chars: Vec<char> = line.chars().collect();
    let mut p = Parser::new(&chars, depth);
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
    (parts, p.opaque, p.evals)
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
    /// Something read evaluates text a variable holds (see [`Line::evals`]).
    evals: bool,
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

impl<'a> Parser<'a> {
    fn new(chars: &'a [char], depth: usize) -> Parser<'a> {
        Parser {
            chars,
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
            evals: false,
        }
    }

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
                    // `(( x ))` evaluates x's value as arithmetic.
                    self.evals |= self.peek(1) == Some('(');
                    if self.qualifier_runs_code() {
                        self.fail("It runs code in a zsh glob qualifier.");
                    }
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
                // Process substitution, and zsh's `=(…)`, which names a file of its output (a word
                // reaches here only at its start: `a=(…)` is an array).
                '<' | '>' | '=' if self.peek(1) == Some('(') => {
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

    /// Whether the cursor starts a word: nothing is written right before it.
    fn starts_word(&self) -> bool {
        self.pos == 0
            || matches!(
                self.chars[self.pos - 1],
                ' ' | '\t' | '\n' | '\r' | ';' | '&' | '|' | '(' | ')'
            )
    }

    /// Whether the bracket at the cursor is zsh's glob qualifiers that run code: written right
    /// after a word (`*(e:'rm x':)`, `*(+f)`), not after `=` (an array) and with no `|` in it (a
    /// pattern's alternatives).
    fn qualifier_runs_code(&self) -> bool {
        if self.starts_word() || self.chars[self.pos - 1] == '=' {
            return false;
        }
        // `if(true)`, `while(…)`: a reserved word before a subshell.
        let before: String = self.chars[..self.pos]
            .iter()
            .rev()
            .take_while(|c| !c.is_whitespace() && !matches!(c, ';' | '&' | '|' | '(' | ')'))
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        if RESERVED.contains(&before.as_str()) {
            return false;
        }
        let mut depth = 0usize;
        let mut quote = None;
        let mut code = false;
        for (i, &c) in self.chars[self.pos..].iter().enumerate() {
            match (quote, c) {
                (Some(q), c) if c == q => quote = None,
                (Some(_), _) => {}
                (None, '\'' | '"') => quote = Some(c),
                (None, '(') => depth += 1,
                (None, ')') => {
                    depth -= 1;
                    if depth == 0 {
                        return code;
                    }
                }
                (None, '|') if depth == 1 => return false,
                (None, 'e' | '+') if depth == 1 => code = true,
                _ => {}
            }
            if i > 4096 {
                break;
            }
        }
        code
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
                        // follows at once: read on from the bracket's end. The first is arithmetic.
                        self.evals = true;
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
                self.evals = true;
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
                if braced_pattern(&inside) {
                    self.fail(HELD_PATTERN);
                }
                self.evals |= braced_evaluates(&inside);
                if braced_is_one(&inside) {
                    Expansion::Text
                } else {
                    Expansion::Words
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
                let mut pattern = false;
                while let Some(op) = self.peek(0).filter(|c| matches!(c, '=' | '~' | '^')) {
                    pattern |= op == '~';
                    text.push(op);
                    self.pos += 1;
                }
                if pattern {
                    self.fail(HELD_PATTERN);
                }
                if self.peek(0) == Some('{') {
                    text.push_str("{…}");
                    if braced_pattern(&self.braced()) {
                        self.fail(HELD_PATTERN);
                    }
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
                // zsh reads `$a[@]` as a's words and `$a:h` as a changed, in quotes too. A
                // subscript is arithmetic.
                self.evals |= self.peek(0) == Some('[');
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
            // A lone dollar is a dollar. `$[…]` is arithmetic, whose substitutions are read as the
            // word goes on.
            _ => {
                self.evals |= self.peek(1) == Some('[');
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
        let (parts, opaque, evals) = read_all(&inner, self.depth + 1);
        if let Some(why) = opaque {
            self.fail(why);
        }
        self.evals |= evals;
        self.parts.extend(parts);
    }
}

/// Whether `${…}`, with `inside` between its braces, is one word in double quotes whatever it
/// holds: a name (`x`, `1`, `#`), its length (`#x`), or a name with only written text after it
/// (`x:-a`, `x%.*`, `x:0:3`, `a[0]`). An indirect name (`!n`, which may be `a[@]`), anything
/// nested (`y:-$=x`, `y:-${(f)x}`), `@` (`a[@]`, `x@Q`) and zsh's flags (`(f)x`, `=x`, `~x`)
/// may make several.
fn braced_is_one(inside: &str) -> bool {
    if inside.contains(['$', '`', '@']) {
        return false;
    }
    let name = inside
        .strip_prefix('#')
        .filter(|rest| !rest.is_empty())
        .unwrap_or(inside);
    name.starts_with(|c: char| {
        c.is_ascii_alphanumeric() || matches!(c, '_' | '#' | '?' | '-' | '*')
    })
}

/// Whether `${…}` evaluates text a variable holds: a subscript or an offset is arithmetic
/// (`${a[x]}`, `${s:x}`), `${!x}` reads the name x holds, `${x@P}` expands it as a prompt, and
/// zsh's flags can evaluate it (`${(e)x}`).
fn braced_evaluates(inside: &str) -> bool {
    inside.contains('[')
        || inside.starts_with(['!', '('])
        || inside.contains("@P")
        || inside
            .split_once(':')
            .is_some_and(|(_, rest)| !rest.starts_with(['-', '=', '+', '?']))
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
/// program Trek doesn't know, a word may be a command it runs (`op run -- env -S '${X}'`). (`ag`
/// isn't one: its `--pager` runs a command line.)
const RUNS_NOTHING: &[&str] = &[
    "echo", "printf", "grep", "egrep", "fgrep", "rg", "jq", "yq", "cat", "head", "tail", "wc",
    "cut", "tr", "ls", "base64",
];

/// Whether the command at `words[at]` surely runs nothing it's given: it's named plainly and is
/// one of [`RUNS_NOTHING`]. `printf -v` isn't: bash evaluates the name it's given, and a
/// subscript in it runs its `$(…)`.
fn runs_nothing(words: &[Word], at: usize) -> bool {
    let word = &words[at];
    let name = program_name(&word.text);
    word.kind == WordKind::Fixed
        && RUNS_NOTHING.contains(&name.as_str())
        && !(name == "printf" && words[at + 1..].iter().any(|w| w.text.starts_with("-v")))
}

/// Whether the word at `at` is surely data. Every program that may receive it, at each place
/// before it where the wrapper's command may start, has to either run nothing (`timeout 5
/// printf %s env '$x'`) or read it as data (gh's `--jq '…'`): a program Trek doesn't know may
/// run it (`op run -- env …`, `caffeinate -i hyperfine echo '…'`). A place where a command may
/// start is never data.
pub(super) fn is_data(words: &[Word], sure: &std::collections::BTreeSet<usize>, at: usize) -> bool {
    if at < 2 {
        return false;
    }
    let mut receivers = sure.range(1..at).peekable();
    receivers.peek().is_some()
        && !sure.contains(&at)
        && receivers
            .all(|&program| runs_nothing(words, program) || is_data_value(words, program, at))
}

/// Flags whose value a program reads as data, never as a command line: gh's jq filter and Go
/// template (`gh run list --jq '.[] | .id'`), which can't run anything, and its title.
const DATA_FLAGS: &[(&str, &[&str])] = &[("gh", &["--jq", "-q", "--template", "-t"])];

/// Whether the word at `at` is the value of one of [`DATA_FLAGS`] of the program at `program`:
/// after the flag (`--jq '…'`) or on it (`--jq='…'`, `-q'…'`).
fn is_data_value(words: &[Word], program: usize, at: usize) -> bool {
    let name = &words[program];
    let Some((_, flags)) = DATA_FLAGS
        .iter()
        .find(|(p, _)| name.kind == WordKind::Fixed && *p == program_name(&name.text))
    else {
        return false;
    };
    let word = &words[at].text;
    flags.iter().any(|flag| {
        let after = at > program + 1
            && words[at - 1].kind == WordKind::Fixed
            && words[at - 1].text == *flag;
        let on = word.strip_prefix(flag).is_some_and(|rest| {
            if flag.starts_with("--") {
                rest.starts_with('=')
            } else {
                !rest.is_empty()
            }
        });
        after || on
    })
}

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

/// A wrapper's flags: (wrapper, short flags that take no value, short flags that take one, long
/// flags that take none, long flags that take one).
type WrapperFlags = (
    &'static str,
    &'static str,
    &'static str,
    &'static [&'static str],
    &'static [&'static str],
);

/// The flags of wrappers Trek knows, from their manuals on macOS, Linux and BSD. A flag not
/// listed may take a value, as sudo's `-h` may (`-h host`, or help). A short flag that takes a
/// value takes the rest of its word, or the next word.
const WRAPPER_FLAGS: &[WrapperFlags] = &[
    ("nice", "", "n", &[], &["--adjustment"]),
    (
        "timeout",
        "fpv",
        "ks",
        &["--foreground", "--preserve-status", "--verbose"],
        &["--kill-after", "--signal"],
    ),
    (
        "gtimeout",
        "fpv",
        "ks",
        &["--foreground", "--preserve-status", "--verbose"],
        &["--kill-after", "--signal"],
    ),
    ("caffeinate", "dimsu", "tw", &[], &[]),
    (
        "env",
        "0iv",
        "aCLPSUu",
        &[
            "--null",
            "--ignore-environment",
            "--debug",
            "--list-signal-handling",
        ],
        &["--unset", "--chdir", "--split-string", "--argv0"],
    ),
    (
        "sudo",
        "AbBEeHiKklNnPSsVv",
        "aCcDgpRrTtUu",
        &[
            "--askpass",
            "--background",
            "--bell",
            "--preserve-env",
            "--edit",
            "--set-home",
            "--login",
            "--remove-timestamp",
            "--reset-timestamp",
            "--list",
            "--non-interactive",
            "--no-update",
            "--preserve-groups",
            "--stdin",
            "--shell",
            "--validate",
        ],
        &[
            "--auth-type",
            "--close-from",
            "--login-class",
            "--chdir",
            "--group",
            "--host",
            "--prompt",
            "--chroot",
            "--role",
            "--command-timeout",
            "--type",
            "--other-user",
            "--user",
        ],
    ),
    ("doas", "Lns", "Cu", &[], &[]),
    (
        "ionice",
        "t",
        "cnpPu",
        &["--ignore"],
        &["--class", "--classdata", "--pid", "--pgid", "--uid"],
    ),
    (
        "stdbuf",
        "",
        "eio",
        &[],
        &["--input", "--output", "--error"],
    ),
    ("setsid", "cfw", "", &["--ctty", "--fork", "--wait"], &[]),
    (
        "flock",
        "eFnosux",
        "cEw",
        &[
            "--shared",
            "--exclusive",
            "--unlock",
            "--nonblock",
            "--nb",
            "--close",
            "--no-fork",
            "--verbose",
        ],
        &["--timeout", "--wait", "--conflict-exit-code", "--command"],
    ),
    ("lockf", "knpsTw", "t", &[], &[]),
    ("command", "pVv", "", &[], &[]),
    ("exec", "cl", "a", &[], &[]),
    (
        "time",
        "ahlpqVv",
        "fo",
        &["--append", "--portability", "--quiet", "--verbose"],
        &["--format", "--output"],
    ),
    ("unbuffer", "p", "", &[], &[]),
    ("chronic", "ev", "", &[], &[]),
];

/// Whether the wrapper `name`'s flag word `flag` takes the next word as its value: `None` where
/// Trek doesn't know.
pub(super) fn flag_takes_value(name: &str, flag: &str) -> Option<bool> {
    let (_, none, value, long_none, long_value) = WRAPPER_FLAGS
        .iter()
        .find(|(wrapper, ..)| *wrapper == name)?;
    if let Some(long) = flag.strip_prefix("--").filter(|long| !long.is_empty()) {
        let (long, attached) = match long.split_once('=') {
            Some((long, _)) => (long, true),
            None => (long, false),
        };
        let long = format!("--{long}");
        let known = long_none.contains(&long.as_str()) || long_value.contains(&long.as_str());
        return known.then(|| !attached && long_value.contains(&long.as_str()));
    }
    let cluster = flag
        .strip_prefix('-')
        .filter(|cluster| !cluster.is_empty())?;
    for (at, letter) in cluster.char_indices() {
        if value.contains(letter) {
            return Some(cluster[at + letter.len_utf8()..].is_empty());
        }
        if !none.contains(letter) {
            return None;
        }
    }
    Some(false)
}

/// Wrappers that read every `NAME=value` before their command as a variable to set, never as
/// the command: `env A=1 gh …`, `sudo A=1 gh …`.
pub(super) fn assigns(name: &str) -> bool {
    matches!(name, "env" | "sudo")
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

/// The flags that hand the interpreter `name` its code, if it's one.
fn interpreter(name: &str) -> Option<&'static [&'static str]> {
    INTERPRETERS
        .iter()
        .find(|(n, _)| *n == name || (*n == "python" && name.starts_with("python")))
        .map(|(_, flags)| *flags)
}

/// What a string needs in it to be read as a command line: where it may run, anything a shell
/// reads (`su -c '$X'`, `op run -- env -S '${X}'`); as data, a space or `;|&`, as before.
const WIDE: &[char] = &[
    ' ', '\t', '\n', ';', '|', '&', '$', '`', '(', ')', '<', '>', '\'', '"', '\\', '*', '?', '[',
    '{',
];
const NARROW: &[char] = &[' ', '\t', '\n', ';', '|', '&'];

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
    if SHELLS.contains(&name.as_str()) {
        follow_shell(part, out, depth);
        return;
    }
    // `command -v rm` only asks where `rm` is.
    let asks_only = name == "command"
        && part
            .words
            .get(1)
            .is_some_and(|w| w.text == "-v" || w.text == "-V");
    let wraps = WRAPPERS.contains(&name.as_str()) && !asks_only;
    if wraps {
        part.wraps_from = Some(1);
        split_env_strings(&mut part.words);
    }
    if let Some(flags) = interpreter(&name) {
        follow_interpreter(&mut part, flags, out, false);
    } else {
        follow_program(&mut part, 0, out, depth, false, true);
    }
    if wraps {
        follow_wrapped(&mut part, out, depth);
    }
    out.parts.push(part);
}

/// What a program Trek knows does with the words of the command that starts at `words[at]`, at
/// a line's start or wrapped (`nice find …`, `builtin trap …`): the commands it runs (`find
/// -exec`, `trap '…'`, `alias x='…'`, `eval`, `source /dev/stdin`), the code it holds (`awk`,
/// `git -c`), and the words it fills in (`xargs`, `parallel`). `guessed`: the command may not
/// run at all, being only another program's data. `sure`: a command surely may start here, so
/// what its name alone does counts (`fc`, a bare `cmd`); elsewhere only what its words say does
/// (`go build ./cmd` runs no cmd.exe).
fn follow_program(
    part: &mut Part,
    at: usize,
    out: &mut Line,
    depth: usize,
    guessed: bool,
    sure: bool,
) {
    let first = &part.words[at];
    if !first.names_program() {
        return;
    }
    let name = program_name(&first.text);
    // zsh's `r` runs the last command again.
    let zsh_r = first.text == "r";
    let args = &part.words[at + 1..];
    let nested = |text: &str, out: &mut Line| out.absorb(parse_at(text, depth + 1), guessed);
    let unreadable = |why: &'static str, out: &mut Line| out.not_read(why, guessed);
    // `eval -- '…'`, `trap -- '…' EXIT`, `source -- f`: what follows `--`.
    let after_dashes = |args: &[Word]| -> usize {
        usize::from(
            args.first()
                .is_some_and(|w| w.kind == WordKind::Fixed && w.text == "--"),
        )
    };
    match name.as_str() {
        "eval" => {
            let args = &args[after_dashes(args)..];
            if args.iter().any(|w| !w.known()) {
                unreadable("It runs text only known when it runs.", out);
            } else {
                let text = join(args);
                nested(&text, out);
            }
            part.transparent = at == 0;
        }
        "cmd" => {
            // `//c` is how Git Bash users write `/c` (its path conversion would turn `/c` into
            // `C:/`).
            let flag = args.iter().position(|w| {
                let flag = w.text.to_ascii_lowercase();
                matches!(flag.trim_start_matches('/'), "c" | "k" | "r") && flag.starts_with('/')
            });
            match flag {
                Some(c) if args[c + 1..].iter().all(Word::known) => {
                    // What follows is read as cmd.exe reads it: `cmd /c d^el x` runs `del`.
                    let text = join(&args[c + 1..]);
                    out.absorb(parse_cmd_at(&text, depth + 1), guessed);
                    part.transparent = at == 0;
                }
                Some(_) => unreadable("It runs text only known when it runs.", out),
                None if sure => unreadable("It runs text only known when it runs.", out),
                None => {}
            }
        }
        "powershell" | "pwsh" => {
            let flag = |w: &Word| w.text.to_ascii_lowercase();
            let code = args.iter().position(|w| {
                let f = flag(w);
                f.len() > 1 && f.starts_with('-') && "-command".starts_with(&f)
            });
            let encoded = args.iter().any(|w| {
                let f = flag(w);
                f.len() > 2 && f.starts_with("-e") && "-encodedcommand".starts_with(&f)
            });
            let file = args.iter().any(|w| {
                let f = flag(w);
                f.len() > 1 && f.starts_with('-') && "-file".starts_with(&f)
            });
            if encoded {
                unreadable("Its command is encoded.", out);
            } else if let Some(c) = code {
                if args[c + 1..].iter().all(Word::known) {
                    let text = join(&args[c + 1..]);
                    nested(&text, out);
                    part.transparent = at == 0;
                } else {
                    unreadable("It runs text only known when it runs.", out);
                }
            } else if !file && args.is_empty() && sure {
                unreadable("It reads its commands from somewhere Trek can't see.", out);
            }
        }
        "find" => {
            let mut i = 0;
            while i < args.len() {
                if matches!(
                    args[i].text.as_str(),
                    "-exec" | "-execdir" | "-ok" | "-okdir"
                ) {
                    let end = args[i + 1..]
                        .iter()
                        .position(|w| w.text == ";" || w.text == "+")
                        .map_or(args.len(), |e| e + i + 1);
                    let mut words = args[i + 1..end].to_vec();
                    // `{}` is each file found: any name at all.
                    for word in &mut words {
                        word.filled_in |= word.text.contains("{}");
                    }
                    let inner = Part {
                        words,
                        ..Part::default()
                    };
                    let mut runs = Line::default();
                    follow(inner, &mut runs, depth + 1);
                    out.absorb(runs, guessed);
                    i = end;
                }
                i += 1;
            }
        }
        "fd" | "fdfind" => {
            let exec = args
                .iter()
                .position(|w| matches!(w.text.as_str(), "-x" | "-X" | "--exec" | "--exec-batch"));
            if let Some(x) = exec {
                let mut words = args[x + 1..].to_vec();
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
                let mut runs = Line::default();
                follow(inner, &mut runs, depth + 1);
                out.absorb(runs, guessed);
            }
        }
        "git" => {
            // `git -c alias.x='!rm y' x` and `-c core.sshCommand=…`: a value can be a command.
            let values: Vec<String> = args
                .iter()
                .zip(args.iter().skip(1))
                .filter(|(flag, _)| flag.text == "-c")
                .map(|(_, value)| value.text.clone())
                .collect();
            if !values.is_empty() {
                add_code(part, values.join("\n"));
            }
        }
        "alias" => {
            let values: Vec<String> = args
                .iter()
                .filter_map(|w| w.text.split_once('=').map(|(_, v)| v.to_string()))
                .collect();
            for value in values {
                nested(&value, out);
            }
            if args.iter().any(|w| w.filled_in) {
                unreadable("It runs text only known when it runs.", out);
            }
        }
        "trap" => {
            // `trap -p` and `trap -l` only list.
            let args = &args[after_dashes(args)..];
            let code = args.first().filter(|w| {
                !(w.kind == WordKind::Fixed && w.text.starts_with('-') && w.text.len() > 1)
            });
            match code {
                Some(code) if code.known() => {
                    let text = code.text.clone();
                    nested(&text, out);
                }
                Some(_) => unreadable("It runs text only known when it runs.", out),
                None => {}
            }
        }
        "awk" | "gawk" | "nawk" | "mawk" => {
            // Its first plain word is its program, and `system()` runs commands from it.
            let code = args
                .iter()
                .find(|w| !w.text.starts_with('-'))
                .map(|w| w.text.clone());
            if let Some(code) = code {
                add_code(part, code);
            }
        }
        // History: `fc -s old=new` runs an earlier command again, changed; `fc -l` only lists.
        "fc" if sure
            && !args.iter().any(|w| {
                w.text.starts_with('-') && !w.text.starts_with("--") && w.text.contains('l')
            }) =>
        {
            unreadable(
                "It runs a command from the shell's history, which Trek can't see.",
                out,
            );
        }
        "r" if zsh_r && sure => unreadable(
            "It runs a command from the shell's history, which Trek can't see.",
            out,
        ),
        "source" | "." => {
            let args = &args[after_dashes(args)..];
            if let Some(file) = args.first() {
                read_script(file, part.stdin.as_ref(), out, depth, guessed);
            }
        }
        // Filling words in only changes how a deny reads them: where they're only data, as
        // before.
        "xargs" if !guessed => {
            let more = fill_xargs(&mut part.words[at..]);
            part.more_from_input |= more;
        }
        "parallel" if !guessed => {
            let more = fill_parallel(&mut part.words[at..]);
            part.more_from_input |= more;
        }
        _ => {}
    }
}

/// A wrapper's words (`nice`, `timeout 5`, `sudo`): what runs at each place its command could
/// start (`nice xargs gh pr`, `builtin trap '…' EXIT`, `timeout 5 sh -c '…'`), and strings among
/// them that may be command lines.
fn follow_wrapped(part: &mut Part, out: &mut Line, depth: usize) {
    // Where this wrapper, or one it surely wraps, may start its command; how far it may run
    // strings (`sudo -s '…'`); and how far a string may still run under a word that only names
    // such a wrapper (`nice foo sudo -s 'a; b'`, `rg -n sudo -g '*.rs'`).
    let (sure_starts, sure_to) = super::wrapped(&part.words, &[0]);
    let runs_to = super::string_reach(&part.words);
    let reaches = |to: Option<usize>, i: usize| to.is_some_and(|to| i <= to);
    for i in 1..part.words.len() {
        let data = is_data(&part.words, &sure_starts, i);
        let word = part.words[i].clone();
        let name = program_name(&word.text);
        let runs_strings = reaches(runs_to, i);
        if word.names_program() && !word.text.starts_with('-') {
            if SHELLS.contains(&name.as_str()) || name == "eval" {
                let inner = Part {
                    words: part.words[i..].to_vec(),
                    stdin: part.stdin.clone(),
                    ..Part::default()
                };
                let mut runs = Line::default();
                follow(inner, &mut runs, depth + 1);
                out.absorb(runs, data);
                if data {
                    continue;
                }
                break;
            }
            // `timeout 30 python3 -c '…'`: the code is this part's to look in. Where the name is
            // only another program's data (`timeout 5 printf %s python3 -c "$x"`), code Trek
            // can't read may not run at all.
            if let Some(flags) = interpreter(&name) {
                let mut inner = Part {
                    words: part.words[i..].to_vec(),
                    stdin: part.stdin.clone(),
                    ..Part::default()
                };
                follow_interpreter(&mut inner, flags, out, data);
                if let Some(code) = inner.code {
                    add_code(part, code);
                }
            } else {
                follow_program(part, i, out, depth, data, sure_starts.contains(&i));
            }
        }
        // A string runs only under a wrapper that runs strings, or a program among its words
        // that may, and only among that wrapper's own words (`sudo -s '…'`, `env -S '…'`).
        // Past them it's an argument of the program the wrapper runs, read as commands in case
        // that program runs it; only where that program surely doesn't (`timeout 5 printf %s
        // '…'`), or reads it as data (gh's `--jq '.[] | .id'`), does a command found in it
        // count just where it surely is one.
        let line_in_it = if reaches(sure_to, i) || (runs_strings && !data) {
            WIDE
        } else {
            NARROW
        };
        if word.kind == WordKind::Fixed && word.text.contains(line_in_it) {
            let guessed = !runs_strings && data;
            out.absorb(parse_at(&word.text, depth + 1), guessed);
            // A flag's value written onto it: `su -c'…'`, `--command=…`.
            let value = match word.text.strip_prefix("--") {
                Some(long) => long.split_once('=').map(|(_, v)| v),
                None => word.text.strip_prefix('-').and_then(|f| f.get(1..)),
            };
            if let Some(value) = value.filter(|v| !v.is_empty()) {
                out.absorb(parse_at(value, depth + 1), guessed);
            }
        }
    }
}

/// More code for a deny to look in.
fn add_code(part: &mut Part, code: String) {
    part.code = Some(match part.code.take() {
        Some(earlier) => format!("{earlier}\n{code}"),
        None => code,
    });
}

/// `sh -c '…'` is what's in the string; `sh` fed from a pipe could be anything; `sh x.sh` is a
/// program like any other. Its options are read as bash, zsh and sh read them, up to `--`, `-`
/// or its first operand, which `-c` makes its code: `bash -c -x '…'` runs the string. fish and
/// csh take the word right after `-c`, so each word from there to the first operand is read as
/// code. A word only known when it runs may be an option, `-c` even (`bash "$F" '…'`): every
/// word after it may then be code.
fn follow_shell(mut part: Part, out: &mut Line, depth: usize) {
    let words = &part.words;
    let mut i = 1;
    // Where its code may begin: right after the flags that hold `c`.
    let mut code_from = None;
    let mut simple = true;
    let mut from_stdin = false;
    let mut operand = None;
    // A word only known when it runs, where an option may be.
    let mut unsure = None;
    while let Some(word) = words.get(i) {
        let w = word.text.as_str();
        if !word.known() {
            // A path (`"$S/x.sh"`), or text that can't start a flag, is its script.
            let operand_like = is_process_substitution(word)
                || word.one_word.as_ref().is_some_and(|around| {
                    around.after.contains(['/', '\\'])
                        || (!around.before.is_empty() && !around.before.starts_with(['-', '+']))
                });
            if operand_like {
                operand = Some(i);
            } else {
                unsure = Some(i);
            }
            simple = false;
            break;
        }
        if w == "--" || w == "-" {
            from_stdin |= w == "-";
            simple = false;
            operand = (i + 1 < words.len()).then_some(i + 1);
            break;
        }
        if let Some(long) = w.strip_prefix("--") {
            simple = false;
            i += 1 + usize::from(matches!(long, "rcfile" | "init-file" | "emulate"));
            continue;
        }
        if let Some(cluster) = w.strip_prefix('-').or_else(|| w.strip_prefix('+')) {
            if w.starts_with('-') && cluster.contains('c') && code_from.is_none() {
                code_from = Some(i + 1);
                simple &= cluster.chars().all(|c| "cleiux".contains(c));
            } else {
                simple = false;
            }
            from_stdin |= cluster.contains('s');
            // These take a value of their own.
            i += 1 + usize::from(cluster.ends_with(['o', 'O']));
            continue;
        }
        operand = Some(i);
        break;
    }
    let run = |at: usize, out: &mut Line| match words.get(at) {
        Some(code) if code.known() => {
            out.absorb(parse_at(&code.text, depth + 1), false);
        }
        Some(_) => out.not_read("It runs text only known when it runs.", false),
        None => {}
    };
    if let Some(from) = code_from {
        let to = match (operand, unsure) {
            (Some(at), None) => at,
            _ => words.len().saturating_sub(1),
        };
        if from > to || from >= words.len() {
            out.not_read(
                "It reads its commands from somewhere Trek can't see.",
                false,
            );
        }
        for at in from..=to.min(words.len().saturating_sub(1)) {
            run(at, out);
        }
        part.transparent = simple && operand == Some(from);
    } else if let Some(at) = unsure {
        for at in at + 1..words.len() {
            run(at, out);
        }
        match &part.stdin {
            Some(body) if body.kind == WordKind::Fixed => {
                out.absorb(parse_at(&body.text, depth + 1), false)
            }
            Some(_) => out.not_read("It runs text only known when it runs.", false),
            None => {}
        }
    } else if operand.is_none() || from_stdin {
        match &part.stdin {
            Some(body) if body.kind == WordKind::Fixed => {
                out.absorb(parse_at(&body.text, depth + 1), false)
            }
            _ => out.not_read(
                "It reads its commands from somewhere Trek can't see.",
                false,
            ),
        }
    } else if let Some(at) = operand {
        read_script(&words[at], part.stdin.as_ref(), out, depth, false);
    }
    out.parts.push(part);
}

/// `<(…)`, `>(…)` or zsh's `=(…)`: a name for a command's output.
fn is_process_substitution(word: &Word) -> bool {
    word.kind == WordKind::Dynamic && matches!(word.text.as_str(), "<(…)" | ">(…)" | "=(…)")
}

/// A script that a shell or `source` runs: a file is a program like any other, but standard
/// input (`/dev/stdin`, `/dev/fd/0`, a name only known when it runs that may be one) is the
/// here-document or here-string it's given, and a process substitution (`<(…)`) is text Trek
/// can't see.
fn read_script(file: &Word, stdin: Option<&Word>, out: &mut Line, depth: usize, guessed: bool) {
    if is_process_substitution(file) {
        out.not_read(
            "It reads its commands from somewhere Trek can't see.",
            guessed,
        );
        return;
    }
    let surely = file.kind == WordKind::Fixed && reads_stdin(&file.text);
    let maybe = match (&file.kind, &file.one_word) {
        (WordKind::Fixed, _) => false,
        (_, None) => true,
        (_, Some(around)) => {
            let end = around.after.trim_end_matches(|c: char| c.is_ascii_digit());
            "/dev/stdin".ends_with(&around.after)
                || ["/dev/fd/", "/proc/self/fd/"]
                    .iter()
                    .any(|path| path.ends_with(end) || end.ends_with("/fd/"))
        }
    };
    if !(surely || maybe) {
        return;
    }
    match stdin {
        Some(body) if body.kind == WordKind::Fixed => {
            out.absorb(parse_at(&body.text, depth + 1), guessed);
        }
        Some(_) => out.not_read("It runs text only known when it runs.", guessed),
        None if surely => out.not_read(
            "It reads its commands from somewhere Trek can't see.",
            guessed,
        ),
        None => {}
    }
}

/// Whether the file at `path` is standard input, or one of the shell's descriptors (a
/// here-string on descriptor 3 is `/dev/fd/3`).
fn reads_stdin(path: &str) -> bool {
    path == "/dev/stdin"
        || path.starts_with("/dev/fd/")
        || (path.starts_with("/proc/") && path.contains("/fd/"))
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
        if code.known() {
            part.code = Some(code.text.clone());
        } else {
            out.not_read("It runs text only known when it runs.", guessed);
        }
    }
}

/// xargs (`words[0]`) puts the words it reads where its replace string is (`-I{}`), or else
/// after the command's own: whether some may go there.
fn fill_xargs(words: &mut [Word]) -> bool {
    let (replaces, mut only_there) = xargs_flags(words);
    for (replace, from, whole) in replaces {
        // BSD's `-J %` puts them in place of a word that is just `%`, or else at the end.
        let mut found = !whole;
        for word in words.iter_mut().skip(from) {
            // A replace string only known when it runs (`-I "$R"`) could be in any word.
            word.filled_in |= replace.as_deref().is_none_or(|r| word.text.contains(r));
            found |= replace.as_deref().is_some_and(|r| word.text == r);
        }
        only_there &= found;
    }
    !only_there
}

/// xargs's own flags, read as GNU and BSD xargs read them, up to its command: the replace strings
/// they set (`-I{}`, `-J %`, `-0rtI%`, `-i`, `--replace=%`), each with the word after it (`None`:
/// only known when it runs) and whether it must be a word of its own (`-J`), and whether what it
/// reads surely goes only there. A count (`-n`, `-L`, `-l`, `--max-args`, `--max-lines`) has GNU
/// xargs add it at the end again. A flag it doesn't know could take the next word or not: past
/// one nothing is sure, and the search for replace strings goes on as if the next word were its
/// value. A word only known when it runs may be a flag that sets one.
#[allow(clippy::type_complexity)]
fn xargs_flags(words: &[Word]) -> (Vec<(Option<String>, usize, bool)>, bool) {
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
            replaces.push((None, i + 1, false));
        } else if text == "--" {
            break;
        } else if let Some(long) = text.strip_prefix("--") {
            let (name, value) = match long.split_once('=') {
                Some((name, value)) => (name, Some(value)),
                None => (long, None),
            };
            match name {
                "replace" => replaces.push((Some(value.unwrap_or("{}").to_string()), i + 1, false)),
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
                        replaces.push((
                            value.map(str::to_string),
                            i + 1 + usize::from(next),
                            letter == 'J',
                        ));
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
    replaces.retain(|(replace, ..)| replace.as_deref() != Some(""));
    let only_there = sure && !replaces.is_empty();
    (replaces, only_there)
}

/// GNU parallel (`words[0]`) puts its inputs (from `:::` on, or read) where its replacement
/// strings are (`{}`, `{.}`, `-I @@`'s `@@`), or else last. Where it can't be told which strings
/// those are, any word may be one.
fn fill_parallel(words: &mut [Word]) -> bool {
    let strings = parallel_strings(words);
    let mut inputs = false;
    for word in words.iter_mut().skip(1) {
        inputs |= matches!(word.text.as_str(), ":::" | "::::" | ":::+" | "::::+");
        let named = strings
            .as_ref()
            .is_none_or(|s| s.iter().any(|s| word.text.contains(s.as_str())));
        word.filled_in |= inputs || named || (word.text.contains('{') && word.text.contains('}'));
    }
    true
}

/// The replacement strings GNU parallel's flags set besides `{}` and its kin (`-I @@`, `--er
/// x`), read up to its command; `None` if that can't be told: a flag Trek doesn't know (or a
/// shortened one), one that defines them another way (`--rpl`, `--parens`, `--arg-sep`), or a
/// word only known when it runs.
fn parallel_strings(words: &[Word]) -> Option<Vec<String>> {
    // Flags that take no value; that take one; that take a replacement string.
    const NONE: &[&str] = &[
        "0",
        "null",
        "k",
        "keep-order",
        "u",
        "ungroup",
        "v",
        "verbose",
        "q",
        "quote",
        "tag",
        "lb",
        "line-buffer",
        "bar",
        "progress",
        "eta",
        "dry-run",
        "dryrun",
        "X",
        "m",
        "xargs",
        "will-cite",
        "no-notice",
        "files",
        "shuf",
        "group",
        "t",
        "plus",
        "pipe",
    ];
    const VALUE: &[&str] = &[
        "j",
        "jobs",
        "P",
        "max-procs",
        "n",
        "max-args",
        "N",
        "L",
        "max-lines",
        "l",
        "d",
        "delimiter",
        "a",
        "arg-file",
        "C",
        "colsep",
        "halt",
        "joblog",
        "results",
        "res",
        "delay",
        "timeout",
        "retries",
        "nice",
        "memfree",
        "load",
        "block",
        "tmpdir",
        "workdir",
        "wd",
        "S",
        "sshlogin",
        "sshloginfile",
        "slf",
        "env",
        "header",
        "return",
        "basefile",
        "bf",
        "transferfile",
        "tf",
        "s",
        "max-chars",
        "E",
        "eof",
        "tagstring",
    ];
    const STRING: &[&str] = &[
        "I",
        "er",
        "extensionreplace",
        "bnr",
        "basenamereplace",
        "dnr",
        "dirnamereplace",
        "bner",
        "basenameextensionreplace",
        "seqreplace",
        "slotreplace",
    ];
    let mut strings = vec![];
    let mut i = 1;
    // The word after `i`, as a flag's value.
    let next = |i: &mut usize| -> Option<String> {
        *i += 1;
        let word = words.get(*i)?;
        (word.kind == WordKind::Fixed).then(|| word.text.clone())
    };
    while let Some(word) = words.get(i) {
        if word.kind != WordKind::Fixed {
            return None;
        }
        let text = word.text.as_str();
        if text == "--" || !text.starts_with('-') || text == "-" {
            break;
        }
        if let Some(long) = text.strip_prefix("--") {
            let (name, value) = match long.split_once('=') {
                Some((name, value)) => (name, Some(value.to_string())),
                None => (long, None),
            };
            if name == "replace" {
                strings.push(value.unwrap_or_else(|| "{}".to_string()));
            } else if VALUE.contains(&name) || STRING.contains(&name) {
                let value = match value {
                    Some(value) => value,
                    None => next(&mut i)?,
                };
                if STRING.contains(&name) {
                    strings.push(value);
                }
            } else if !NONE.contains(&name) {
                return None;
            }
        } else {
            let cluster = &text[1..];
            for (at, letter) in cluster.char_indices() {
                let rest = &cluster[at + letter.len_utf8()..];
                let flag = &cluster[at..at + letter.len_utf8()];
                if letter == 'i' {
                    strings.push(if rest.is_empty() { "{}" } else { rest }.to_string());
                    break;
                }
                if NONE.contains(&flag) {
                    continue;
                }
                if VALUE.contains(&flag) || STRING.contains(&flag) {
                    let value = if rest.is_empty() {
                        next(&mut i)?
                    } else {
                        rest.to_string()
                    };
                    if STRING.contains(&flag) {
                        strings.push(value);
                    }
                    break;
                }
                return None;
            }
        }
        i += 1;
    }
    Some(strings)
}

/// `env -S '…'` splits its string into words and reads them as its own, in the string's place:
/// `env -S 'gh pr' merge 1` runs `gh pr merge 1`, and `env -S '-u X gh'` unsets X first. Every
/// env among a wrapper's words gets its strings put in so.
fn split_env_strings(words: &mut Vec<Word>) {
    // env's short flags that take a value.
    const VALUE: &str = "aCLPSu";
    let mut budget = MAX_BRACKETS;
    let mut i = 0;
    while i < words.len() {
        if !(words[i].names_program() && program_name(&words[i].text) == "env") {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        while let Some(word) = words.get(j) {
            if word.kind != WordKind::Fixed || budget == 0 {
                break;
            }
            let text = word.text.clone();
            // Its string, and how many words it and its flag take.
            let split = if let Some(rest) = text.strip_prefix("--split-string") {
                match rest.strip_prefix('=') {
                    Some(value) => Some((Word::fixed(value), 1)),
                    None if rest.is_empty() => words.get(j + 1).map(|w| (w.clone(), 2)),
                    None => None,
                }
            } else if text == "--" {
                None
            } else if text.starts_with("--") {
                // `--unset X`, `--chdir D` and `--argv0 A` take the next word.
                j += 1 + usize::from(matches!(text.as_str(), "--unset" | "--chdir" | "--argv0"));
                continue;
            } else if text == "-" {
                j += 1;
                continue;
            } else if let Some(cluster) = text.strip_prefix('-') {
                // The first letter that takes a value takes the rest, or the next word.
                match cluster.char_indices().find(|(_, c)| VALUE.contains(*c)) {
                    Some((at, 'S')) => {
                        let rest = &cluster[at + 1..];
                        if rest.is_empty() {
                            words.get(j + 1).map(|w| (w.clone(), 2))
                        } else {
                            Some((Word::fixed(rest), 1))
                        }
                    }
                    Some((at, _)) => {
                        j += 1 + usize::from(cluster[at + 1..].is_empty());
                        continue;
                    }
                    None => {
                        j += 1;
                        continue;
                    }
                }
            } else {
                None
            };
            let Some((value, used)) = split else {
                break;
            };
            budget -= 1;
            let end = (j + used).min(words.len());
            // What it's split into is env's next words: flags, maybe, or its command.
            words.splice(j..end, env_split(&value));
        }
        i += 1;
    }
}

/// The words `env -S` makes of its string: split at blanks, with quotes and backslashes read; a
/// `#` that starts a word begins a comment, and `\c` ends the string. `${X}` is only known when
/// it runs.
fn env_split(value: &Word) -> Vec<Word> {
    if !value.known() {
        return vec![Word::dynamic(value.text.clone())];
    }
    let mut out = vec![];
    let mut text = String::new();
    let (mut open, mut dynamic) = (false, false);
    let mut quote: Option<char> = None;
    let mut chars = value.text.chars();
    let mut end = |text: &mut String, open: &mut bool, dynamic: &mut bool| {
        if std::mem::take(open) {
            let text = std::mem::take(text);
            out.push(if std::mem::take(dynamic) {
                Word::dynamic(text)
            } else {
                Word::fixed(text)
            });
        }
    };
    while let Some(c) = chars.next() {
        match (quote, c) {
            (None, ' ' | '\t' | '\n' | '\r' | '\x0b' | '\x0c') => {
                end(&mut text, &mut open, &mut dynamic);
            }
            (None, '#') if !open => break,
            (Some(q), c) if c == q => quote = None,
            (Some('\''), c) => text.push(c),
            (None, '\'' | '"') => {
                quote = Some(c);
                open = true;
            }
            (_, '\\') => {
                open = true;
                match chars.next() {
                    Some('c') | None => break,
                    Some('_') => text.push(' '),
                    Some('t') => text.push('\t'),
                    Some('n') => text.push('\n'),
                    Some('r') => text.push('\r'),
                    Some('f') => text.push('\x0c'),
                    Some('v') => text.push('\x0b'),
                    Some(other) => text.push(other),
                }
            }
            (_, '$') => {
                dynamic = true;
                open = true;
                text.push('$');
            }
            (_, c) => {
                open = true;
                text.push(c);
            }
        }
    }
    end(&mut text, &mut open, &mut dynamic);
    out
}

fn join(words: &[Word]) -> String {
    words
        .iter()
        .map(|w| w.text.as_str())
        .collect::<Vec<_>>()
        .join(" ")
}
