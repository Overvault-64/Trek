//! What was said, as the speaker would have written it. A recognizer writes down the words; this
//! takes out the "um"s and the false starts, follows the corrections ("the red one, no wait, the
//! blue one"), writes the project's names as the project does, lays out lists and line breaks,
//! and does what's asked in ordinary words: "new line", "scratch that", "make that a list",
//! "send it".
//!
//! Rules, not a model, so it takes no time, works on every computer, and can't add anything: a
//! word that comes out was said, or is a name of the project's that was, and what's left out is
//! only hesitation, what was taken back and what was asked for (`nothing_is_added`). It would
//! rather leave a take as it was said than guess. A command counts only said by itself, with a
//! pause or a stop either side; "don't send it" and "add a new line" are words like any others.
//! "Send it" starts an agent, so it's held to more (`sends_from`). The raw words are kept beside
//! the written ones, and undo brings them back.
//!
//! The rules know English. A take in another language goes in as its recognizer wrote it.

#[cfg(any(test, feature = "test-support"))]
use crate::names::spoken;
use crate::names::{EXTENSIONS, Names, plain};
use crate::said::Said;

/// A take, written.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Written {
    pub text: String,
    /// The take ended with "send it", said by itself, or was only that (then `text` is empty):
    /// the message is to go.
    pub send: bool,
}

/// What goes before a word.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Break {
    #[default]
    None,
    Line,
    Paragraph,
    Bullet,
    Number(usize),
}

/// A word of the take: its letters, the marks around them, and the pause before it.
#[derive(Clone, Debug, Default)]
struct Tok {
    open: String,
    core: String,
    marks: String,
    /// `None` when pauses aren't known.
    pause: Option<f32>,
    brk: Break,
    /// Written as it is on purpose (a name, a flag): no rule changes its letters again.
    fixed: bool,
}

impl Tok {
    fn low(&self) -> String {
        plain(&self.core)
    }
    /// As it's spelled, whatever its capitals: "it's" and "its" are two words.
    fn spelled(&self) -> String {
        self.core.to_lowercase().replace('’', "'")
    }
    fn stops(&self) -> bool {
        self.marks.contains(['?', '!', ':']) || self.marks.contains('.') && !self.shortened()
    }
    /// "p.m.", "e.g.", "vs.": its full stop is its own, not the sentence's.
    fn shortened(&self) -> bool {
        self.core.contains('.') && self.core.split('.').all(|p| p.chars().count() == 1)
            || is(&self.low(), &["vs", "approx", "mr", "mrs", "ms", "dr"])
    }
    fn marked(&self) -> bool {
        !self.marks.is_empty()
    }
}

/// A pause that sets words apart from the ones before them.
const APART: f32 = 0.3;

/// `said`, written.
pub fn write(said: &Said, names: &Names) -> Written {
    write_as(said, names, true)
}

/// `said`, written for a field with no message to send: "send it" is words there.
pub fn write_words(said: &Said, names: &Names) -> String {
    write_as(said, names, false).text
}

fn write_as(said: &Said, names: &Names, sends: bool) -> Written {
    if said.foreign {
        return Written {
            text: said.text.trim().to_string(),
            send: false,
        };
    }
    let mut toks = split(said);
    // Looked for in the words as they were heard, before any is left out.
    let send = sends.then(|| sends_from(&toks)).flatten();
    if let Some(from) = send {
        toks.truncate(from);
    }
    if toks.is_empty() {
        return Written {
            send: send.is_some(),
            ..Default::default()
        };
    }
    code(&mut toks, names);
    name(&mut toks, names);
    fillers(&mut toks);
    again(&mut toks);
    commands(&mut toks);
    corrections(&mut toks, names);
    numbered(&mut toks);
    finish(&mut toks);
    Written {
        text: join(&toks),
        send: send.is_some(),
    }
}

fn split(said: &Said) -> Vec<Tok> {
    let mut out: Vec<Tok> = Vec::new();
    let mut at = 0;
    for word in said.text.split_whitespace() {
        // `split_whitespace` gives slices of the text, in order.
        let from = said.text[at..].find(word).map_or(at, |i| at + i);
        at = from + word.len();
        // A stop counts as one only at a word's end: "0.45" and "voice.rs" keep theirs.
        let body = word.trim_start_matches(['"', '“', '‘', '(', '[']);
        let open = word[..word.len() - body.len()].to_string();
        let core = body.trim_end_matches(['.', ',', '?', '!', ';', ':', '…', '"', '”', ')', ']']);
        let marks = body[core.len()..].to_string();
        if core.is_empty() {
            match out.last_mut() {
                Some(last) if open.is_empty() => last.marks.push_str(&marks),
                _ => {}
            }
            continue;
        }
        out.push(Tok {
            open,
            core: core.to_string(),
            marks,
            pause: said.pause_at(from),
            ..Default::default()
        });
    }
    out
}

fn join(toks: &[Tok]) -> String {
    let mut out = String::new();
    for t in toks {
        let first = out.is_empty();
        match t.brk {
            Break::None if first => {}
            Break::None => out.push(' '),
            Break::Line | Break::Paragraph if first => {}
            Break::Line => out.push('\n'),
            Break::Paragraph => out.push_str("\n\n"),
            Break::Bullet => out.push_str(if first { "- " } else { "\n- " }),
            Break::Number(n) => {
                if !first {
                    out.push('\n');
                }
                out.push_str(&format!("{n}. "));
            }
        }
        out.push_str(&t.open);
        out.push_str(&t.core);
        out.push_str(&t.marks);
    }
    out
}

fn is(word: &str, any: &[&str]) -> bool {
    any.contains(&word)
}

fn lows(toks: &[Tok]) -> Vec<String> {
    toks.iter().map(Tok::low).collect()
}

/// A new thought starts at `i`: after a stop, or after a pause.
fn starts(toks: &[Tok], i: usize) -> bool {
    i == 0
        || i >= toks.len()
        || toks[i].brk != Break::None
        || toks[i - 1].stops()
        || toks[i].pause.is_some_and(|p| p >= APART)
}

/// Where the sentence `i` is in starts.
fn sentence(toks: &[Tok], i: usize) -> usize {
    (1..=i)
        .rev()
        .find(|j| toks[*j].brk != Break::None || toks[*j - 1].stops())
        .unwrap_or(0)
}

/// One past the sentence's last word.
fn sentence_end(toks: &[Tok], i: usize) -> usize {
    (i + 1..toks.len())
        .find(|j| toks[*j].brk != Break::None || toks[*j - 1].stops())
        .unwrap_or(toks.len())
}

/// Always written with a capital ("may" and "march" are words of their own too).
const CAPITAL: &[&str] = &[
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
    "January",
    "February",
    "April",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

fn lower_first(t: &mut Tok) {
    let all_capitals = t.core.len() > 1 && !t.core.chars().any(char::is_lowercase);
    let named = is(&t.core, CAPITAL) || t.core == "I" || t.core.starts_with("I'");
    if t.fixed || all_capitals || named {
        return;
    }
    // "iPhone" and "WorkspaceEvent" have capitals of their own.
    if t.core.chars().skip(1).any(char::is_uppercase) {
        return;
    }
    let mut c = t.core.chars();
    if let Some(first) = c.next() {
        t.core = first.to_lowercase().chain(c).collect();
    }
}

fn upper_first(t: &mut Tok) {
    if t.fixed || t.core.chars().skip(1).any(char::is_uppercase) {
        return;
    }
    let mut c = t.core.chars();
    if let Some(first) = c.next() {
        t.core = first.to_uppercase().chain(c).collect();
    }
}

// Code said aloud.

/// Flags a recognizer may write after one long dash ("cargo build — release").
const FLAGS: &[&str] = &[
    "release",
    "workspace",
    "verbose",
    "json",
    "locked",
    "features",
];

/// File endings that are words or letters of their own.
const WORDS_TOO: &[&str] = &["go", "c", "h", "lock", "env", "swift", "java", "vue"];

/// "slash plan" where it starts a take, "dash dash release", "main dot rs".
fn code(toks: &mut Vec<Tok>, names: &Names) {
    let words = lows(toks);
    // A slash command is one only at the start of a message, as the composer reads it.
    if words.first().is_some_and(|w| w == "slash")
        && let Some((command, n)) = names.command(&words[1..])
    {
        let marks = toks[n].marks.clone();
        let ends = toks.len() == n + 1;
        toks[0].core = format!("/{command}");
        toks[0].fixed = true;
        // "Slash compact." is the command and nothing more; "/plan, add …" reads as one line.
        toks[0].marks = if ends {
            String::new()
        } else {
            marks.replace([',', '.'], "")
        };
        toks.drain(1..=n);
        if let Some(next) = toks.get_mut(1) {
            lower_first(next);
        }
    } else if let Some(command) = toks[0].core.strip_prefix('/')
        && let Some((command, 1)) = names.command(&[plain(command)])
    {
        toks[0].core = format!("/{command}");
        toks[0].fixed = true;
        if toks.len() == 1 {
            toks[0].marks.clear();
        }
    }
    let mut i = 0;
    while i < toks.len() {
        let words = lows(&toks[i..toks.len().min(i + 4)]);
        let dash =
            |t: &Tok| t.core.chars().all(|c| matches!(c, '-' | '–' | '—')) || t.low() == "dash";
        // "dash dash workspace", however the dashes were written. One long dash by itself is a
        // sentence's own, unless what follows is only ever a flag.
        let doubled = i > 0
            && matches!(toks[i].core.as_str(), "--" | "—")
            && words.get(1).is_some_and(|w| is(w, FLAGS));
        let dashes = if doubled {
            1
        } else if dash(&toks[i]) && toks.get(i + 1).is_some_and(dash) {
            2
        } else {
            0
        };
        if dashes > 0 && i + dashes < toks.len() {
            // The flags people say most are one word, heard as two: "work space".
            let two = words
                .get(dashes + 1)
                .map(|b| format!("{}{b}", words[dashes]));
            let n = if two.is_some_and(|w| is(&w, &["workspace", "allfeatures", "nofailfast"])) {
                2
            } else {
                1
            };
            let last = i + dashes + n - 1;
            let flag: String = (i + dashes..=last)
                .map(|j| toks[j].core.to_lowercase())
                .collect();
            toks[i].core = format!("--{flag}");
            toks[i].marks = toks[last].marks.clone();
            toks[i].fixed = true;
            toks.drain(i + 1..=last);
        } else if i > 0 && i + 1 < toks.len() && words[0] == "dot" && !toks[i - 1].marked() {
            // "main dot r s", "readme dot md".
            let one = toks[i + 1].core.to_lowercase();
            let two = toks
                .get(i + 2)
                .map(|t| format!("{one}{}", t.core.to_lowercase()));
            let n = if two.as_deref().is_some_and(|e| is(e, EXTENSIONS)) && one.len() == 1 {
                Some((two.unwrap_or_default(), 2))
            } else {
                is(&one, EXTENSIONS).then_some((one, 1))
            };
            let file = |ext: &str| format!("{}.{ext}", toks[i - 1].core.to_lowercase());
            // "The red dot go away": an ending that's a word too needs a file that has it.
            let n = n.filter(|(ext, _)| !is(ext, WORDS_TOO) || names.file(&file(ext)).is_some());
            if let Some((ext, n)) = n {
                toks[i - 1].core = file(&ext);
                toks[i - 1].marks = toks[i + n].marks.clone();
                toks.drain(i..=i + n);
                continue;
            }
        }
        i += 1;
    }
}

/// Words with one right way to write them, whatever a recognizer made of them.
const WRITTEN_SO: &[&str] = &[
    "API",
    "CLI",
    "CSS",
    "HTML",
    "JSON",
    "YAML",
    "TOML",
    "SQL",
    "SSH",
    "URL",
    "HTTP",
    "HTTPS",
    "GitHub",
    "macOS",
    "iOS",
    "iPhone",
    "iPad",
    "JavaScript",
    "TypeScript",
    "SwiftUI",
    "README",
];

/// The project's names, written as it writes them.
fn name(toks: &mut Vec<Tok>, names: &Names) {
    for t in toks.iter_mut().filter(|t| !t.fixed) {
        if names.exact(&t.core).is_some_and(|n| n.shown.len() > 1) {
            t.fixed = true;
        } else if let Some(file) = names.file(&t.core) {
            t.core = file.to_string();
            t.fixed = true;
        } else if let Some(so) = WRITTEN_SO.iter().find(|w| w.eq_ignore_ascii_case(&t.core)) {
            t.core = so.to_string();
            t.fixed = true;
        }
    }
    // An agent or a model; "a haiku" is a poem.
    for i in 0..toks.len() {
        let common = i > 0 && is(&toks[i - 1].low(), &["a", "an", "the", "this", "my"]);
        if !toks[i].fixed
            && !common
            && let Some(model) = names.model(&toks[i].core)
        {
            toks[i].core = model.to_string();
            toks[i].fixed = true;
        }
    }
    // "works on windows": the system, unless they're windows of something.
    for i in 1..toks.len() {
        let ends = toks[i].marked()
            || toks
                .get(i + 1)
                .is_none_or(|t| is(&t.low(), &["and", "or", "but", "too"]));
        if toks[i].core == "windows" && toks[i - 1].low() == "on" && ends {
            toks[i].core = "Windows".into();
        }
    }
    // "the … function": a name beside a word that points to it.
    let mut named = toks.iter().map(|t| t.fixed).collect::<Vec<_>>();
    let mut words = lows(toks);
    let mut i = 0;
    while i < toks.len() {
        if named[i] || !Names::points(&words[i]) {
            i += 1;
            continue;
        }
        let from = sentence(toks, i).max(i.saturating_sub(6));
        let from = (from..i).rev().find(|j| named[*j]).map_or(from, |j| j + 1);
        let to = sentence_end(toks, i).min(i + 7);
        // A comma between keeps the words apart, except one inside the name ("origin, Maine").
        let open = i == 0 || !toks[i - 1].marked();
        let before: &[String] = if open { &words[from..i] } else { &[] };
        let after: &[String] = if toks[i].marked() {
            &[]
        } else {
            &words[i + 1..to]
        };
        if let Some(f) = names.beside(&words[i], before, after) {
            let a = if f.before { i - f.words } else { i + 1 };
            let b = a + f.words;
            let shown = f.shown.to_string();
            replace(toks, a, b, &shown);
            named.splice(a..b, [true]);
            words = lows(toks);
            i = if f.before { a + 2 } else { a + 1 };
            continue;
        }
        i += 1;
    }
    // Where a sentence has named one of the project's names, another said word for word in it is
    // one too: "in the trek-dictate crate, not in trek words".
    let mut i = 0;
    while i < toks.len() {
        let (from, to) = (sentence(toks, i), sentence_end(toks, i));
        let project = |t: &Tok| t.fixed && t.core.contains(['-', '_', '/']);
        if !toks[i].fixed && toks[from..to].iter().any(project) {
            let words = lows(&toks[i..to]);
            if let Some((shown, n)) = names.said(&words)
                && toks[i..i + n - 1].iter().all(|t| !t.marked())
            {
                let shown = shown.to_string();
                replace(toks, i, i + n, &shown);
            }
        }
        i += 1;
    }
}

/// `shown` in place of the words from `a` up to `b`.
fn replace(toks: &mut Vec<Tok>, a: usize, b: usize, shown: &str) {
    let marks = toks[b - 1].marks.clone();
    toks[a].core = shown.to_string();
    toks[a].marks = marks;
    toks[a].fixed = true;
    toks.drain(a + 1..b);
}

// Hesitation.

const FILLERS: &[&str] = &["um", "umm", "uh", "uhm", "uhh", "erm", "er", "mm", "hmm"];

/// Words that can't end a sentence: one before a pause means the speaker wasn't done.
const UNFINISHED: &[&str] = &[
    "a", "an", "the", "and", "but", "or", "so", "then", "to", "of", "in", "on", "for", "with",
    "at", "by", "from", "my", "your", "our", "its", "their", "is", "are", "was", "if", "that",
    "which", "because", "as", "should", "could", "would", "can", "will", "must", "we", "i", "they",
];

/// Of those, the ones that don't end a sentence even where a recognizer put a stop.
const DANGLING: &[&str] = &[
    "a", "an", "the", "and", "but", "or", "my", "your", "our", "their", "because", "if", "we",
    "they", "i",
];

/// What opens a first half that a comma closes.
const OPENERS: &[&str] = &[
    "if", "when", "once", "after", "before", "since", "because", "although", "while", "unless",
    "until",
];

fn fillers(toks: &mut Vec<Tok>) {
    let mut i = 0;
    while i < toks.len() {
        let low = toks[i].low();
        // "Ah" is a word with something to say; between commas or pauses it's a breath.
        let breath = low == "ah" && starts_or_comma(toks, i) && toks[i].marked();
        // "The ER diagram", "a gap of 5 mm".
        let capitals = toks[i].core.len() > 1 && !toks[i].core.chars().any(char::is_lowercase);
        let measure = low == "mm"
            && i > 0
            && toks[i - 1].core.ends_with(|c: char| c.is_ascii_digit())
            && !toks[i - 1].marked();
        let filler = is(&low, FILLERS) && !capitals && !measure || breath;
        if !filler || toks[i].fixed || toks.len() == 1 {
            i += 1;
            continue;
        }
        let gone = toks.remove(i);
        if let Some(next) = toks.get_mut(i) {
            next.pause = match (next.pause, gone.pause) {
                (Some(a), Some(b)) => Some(a.max(b)),
                (a, b) => a.or(b),
            };
        }
        let Some(p) = i.checked_sub(1) else {
            continue;
        };
        let before = toks[p].low();
        let stopped = toks[p].stops() || gone.stops();
        if is(&before, if stopped { DANGLING } else { UNFINISHED }) {
            // "and then, uh, move it"; "check the. Um, sidebar". "I can't log in. Um, …" ended.
            toks[p].marks.clear();
            if stopped && let Some(next) = toks.get_mut(i) {
                lower_first(next);
            }
        } else if !toks[p].stops() && gone.stops() {
            toks[p].marks = gone.marks;
        } else if toks[p].marks == "," && gone.marks == "," {
            // Both commas were there for the "um" ("can you, uh, check"), unless the sentence
            // wants one here anyway: "if it fails, um, try again".
            if !is(&toks[sentence(toks, p)].low(), OPENERS) {
                toks[p].marks.clear();
            }
        }
    }
}

fn starts_or_comma(toks: &[Tok], i: usize) -> bool {
    starts(toks, i) || toks[i - 1].marked()
}

/// Words said twice on the way to the rest: "the, the sidebar", "I think we should, I think we
/// should split it". "Very, very slow" and "that that" are meant.
fn again(toks: &mut Vec<Tok>) {
    const STUTTER: &[&str] = &[
        "the", "a", "an", "i", "we", "you", "they", "it's", "its", "and", "but", "my", "your",
        "can", "if", "this", "when",
    ];
    // Right twice in a row ("turn it on on startup", "what this is is a race"): a stutter only
    // with a comma or a pause between.
    const TWICE: &[&str] = &["is", "in", "on", "to", "of", "at", "for", "with"];
    let mut words: Vec<String> = toks.iter().map(Tok::spelled).collect();
    let mut i = 0;
    while i + 1 < toks.len() {
        let halted = toks[i].marked() || toks[i + 1].pause.is_some_and(|p| p >= APART);
        let stutter = is(&words[i], STUTTER) || is(&words[i], TWICE) && halted;
        if words[i] == words[i + 1] && stutter && !toks[i].stops() {
            drop_words(toks, i, i + 1);
            words.remove(i);
            continue;
        }
        let rest = toks.len() - i;
        let repeated = (2..=(rest / 2).min(7)).rev().find(|n| {
            let (a, b) = (&words[i..i + n], &words[i + n..i + 2 * n]);
            let last = &toks[i + n - 1];
            a == b
                && (is(&a[n - 1], UNFINISHED) || last.marks == "," && *n > 2)
                && (last.marked() || starts(toks, i + n))
                // It goes on: a phrase said twice and left is said twice.
                && i + 2 * n < toks.len()
                && !toks[i + 2 * n - 1].stops()
        });
        match repeated {
            Some(n) => {
                drop_words(toks, i, i + n);
                words.drain(i..i + n);
            }
            None => i += 1,
        }
    }
}

/// Take out the words from `a` to `b`; the next one stands where the first did.
fn drop_words(toks: &mut Vec<Tok>, a: usize, b: usize) {
    let capital = toks[a].core.chars().next().is_some_and(char::is_uppercase);
    let (pause, brk) = (toks[a].pause, toks[a].brk);
    toks.drain(a..b);
    if let Some(t) = toks.get_mut(a) {
        t.pause = pause;
        t.brk = brk;
        if capital {
            upper_first(t);
        } else {
            lower_first(t);
        }
    }
}

// Commands.

enum Command {
    Line,
    Paragraph,
    Scratch,
    ScratchAll,
    List(bool),
}

/// What a phrase said by itself asks for. Only ways of saying it that can't be meant for the
/// agent: "delete that", "scratch everything" and "make it a list" may be about the work.
fn command(words: &[String]) -> Option<Command> {
    let said: Vec<&str> = words
        .iter()
        .map(String::as_str)
        .filter(|w| {
            !is(
                w,
                &[
                    "okay", "ok", "please", "now", "and", "actually", "no", "alright",
                ],
            )
        })
        .collect();
    // All of it was politeness.
    if said.is_empty() || said.len() > 6 {
        return None;
    }
    Some(match said.join(" ").as_str() {
        "new line" | "newline" | "next line" | "start a new line" | "line break" => Command::Line,
        "new paragraph" | "next paragraph" | "start a new paragraph" => Command::Paragraph,
        "scratch that"
        | "strike that"
        | "scratch that last bit"
        | "scratch the last bit"
        | "scratch the last sentence" => Command::Scratch,
        "scratch all that" | "scratch all of that" => Command::ScratchAll,
        "make that a list"
        | "make this a list"
        | "turn that into a list"
        | "put that in a list"
        | "make that a bulleted list"
        | "make that bullet points"
        | "turn that into bullet points" => Command::List(false),
        "make that a numbered list" | "turn that into a numbered list" | "number that list" => {
            Command::List(true)
        }
        _ => return None,
    })
}

/// Where "send it" starts, when the take ends by asking for it. A message starts an agent, which
/// can run commands, so this would rather miss one: the bare words, after a pause and a sentence
/// that's finished and holds nothing back, or the bare words and nothing else. Where pauses aren't
/// known only the second can be told.
fn sends_from(toks: &[Tok]) -> Option<usize> {
    let n = [2, 3].into_iter().find(|n| {
        toks.len() >= *n
            && is(
                &lows(&toks[toks.len() - n..]).join(" "),
                &["send it", "send message", "send the message"],
            )
    })?;
    let from = toks.len() - n;
    let (before, asked) = toks.split_at(from);
    let (last, rest) = asked.split_last()?;
    let halts = |t: &Tok| t.pause.is_some_and(|p| p >= APART);
    let bare = is(&last.marks, &["", ".", "!"])
        && !rest.iter().any(Tok::marked)
        && !asked[1..].iter().any(halts)
        && asked.iter().all(|t| t.open.is_empty());
    (bare && (from == 0 || halts(&asked[0]) && finished(before))).then_some(from)
}

/// Whether what's typed already may go when a take is only "send it": it needs no full stop, but
/// "Draft it and" and "write it but don't" go on into the words.
pub fn may_send(typed: &str) -> bool {
    let toks = split(&typed.into());
    toks.last()
        .is_some_and(|t| is(&t.marks, &["", ".", "!", "?"]))
        && !holds_back(&toks)
}

/// The last sentence is over, and holds nothing back.
fn finished(toks: &[Tok]) -> bool {
    let Some(last) = toks.last().filter(|t| t.stops() && !t.marks.contains(':')) else {
        return false;
    };
    let from = sentence(toks, toks.len() - 1);
    // "Rerun the checks. Okay. … Send it": what's to go is the sentence before.
    const POLITE: &[&str] = &[
        "okay", "ok", "alright", "right", "yes", "yeah", "good", "great", "thanks", "please",
        "now", "so", "um", "uh",
    ];
    if toks[from..].iter().all(|t| is(&t.low(), POLITE)) {
        return finished(&toks[..from]);
    }
    !last.marks.contains('…') && !holds_back(toks)
}

/// The last sentence says not to, or not yet, or goes on into what comes next: "don't", "before
/// you", "ask me first", "and", "press".
fn holds_back(toks: &[Tok]) -> bool {
    const HOLDS: &[&str] = &[
        "not", "never", "no", "nor", "neither", "nothing", "without", "cannot", "dont", "wont",
        "cant", "isnt", "stop", "hold", "wait", "before", "until", "till", "unless", "when",
        "whenever", "once", "after", "if",
    ];
    const ASKS: &[[&str; 2]] = &[["ask", "me"], ["let", "me"], ["check", "with"]];
    const INTO: &[&str] = &[
        "say", "says", "said", "saying", "called", "reads", "read", "titled", "labeled",
        "labelled", "named", "do", "does", "did", "just", "lets", "be", "to", "press", "click",
        "tap", "hit", "type", "select", "choose", "pick", "then", "please",
    ];
    let Some(end) = toks.len().checked_sub(1) else {
        return true;
    };
    let said: Vec<&Tok> = toks[sentence(toks, end)..]
        .iter()
        .filter(|t| !is(&t.low(), FILLERS))
        .collect();
    let words: Vec<String> = said.iter().map(|t| t.low()).collect();
    let Some(last) = words.last() else {
        return true;
    };
    is(last, DANGLING)
        || is(last, INTO)
        || words.iter().any(|w| is(w, HOLDS))
        || said.iter().any(|t| t.spelled().ends_with("n't"))
        || words.windows(2).any(|w| ASKS.iter().any(|a| w == a))
}

/// Do what's asked in the take, in order.
fn commands(toks: &mut Vec<Tok>) {
    let mut i = 0;
    while i < toks.len() {
        if !apart(toks, i) || leads_on(toks, i) {
            i += 1;
            continue;
        }
        let found = (i + 1..=toks.len().min(i + 8)).rev().find_map(|end| {
            if !(end == toks.len() || apart(toks, end)) {
                return None;
            }
            command(&lows(&toks[i..end])).map(|c| (c, end))
        });
        let Some((what, end)) = found else {
            i += 1;
            continue;
        };
        // A question ("New line?") asks; it doesn't tell.
        if toks[end - 1].marks.contains('?') {
            i = end;
            continue;
        }
        match what {
            Command::Line | Command::Paragraph => {
                let brk = if matches!(what, Command::Line) {
                    Break::Line
                } else {
                    Break::Paragraph
                };
                toks.drain(i..end);
                if let Some(p) = i.checked_sub(1) {
                    if toks[p].marks == "," {
                        toks[p].marks.clear();
                    }
                    if let Some(next) = toks.get_mut(i) {
                        next.brk = brk;
                        upper_first(next);
                    }
                }
            }
            Command::Scratch if i == 0 => i = end,
            Command::Scratch => {
                let from = sentence(toks, i - 1);
                let (brk, first) = (toks[from].brk, from == 0);
                toks.drain(from..end);
                if let Some(next) = toks.get_mut(from) {
                    next.brk = brk;
                    if first || toks[from - 1].stops() {
                        upper_first(&mut toks[from]);
                    }
                }
                i = from;
            }
            Command::ScratchAll => {
                toks.drain(..end);
                if let Some(next) = toks.first_mut() {
                    upper_first(next);
                }
                i = 0;
            }
            Command::List(numbered) => match listed(toks, i, numbered) {
                Some(list) => {
                    let from = sentence(toks, i - 1);
                    let n = list.len();
                    toks.splice(from..end, list);
                    i = from + n;
                    if let Some(next) = toks.get_mut(i)
                        && next.brk == Break::None
                    {
                        next.brk = Break::Paragraph;
                        upper_first(next);
                    }
                }
                // Nothing there to make one of: the words stay.
                None => i = end,
            },
        }
    }
}

/// A command may start or end at `i`: a pause there, or a stop where pauses aren't known. A
/// recognizer puts a comma, or nothing, where a speaker paused, and a stop where they didn't.
fn apart(toks: &[Tok], i: usize) -> bool {
    match toks.get(i).map(|t| t.pause) {
        _ if i == 0 => true,
        None => true,
        Some(Some(p)) => p >= APART || (toks[i - 1].stops() && p > 0.),
        Some(None) => toks[i - 1].stops() || toks[i].brk != Break::None,
    }
}

/// The words before `i` go on into it, pause or none: "but don't … scratch that", "the button
/// should say … new line", "it's on the … next line".
fn leads_on(toks: &[Tok], i: usize) -> bool {
    const INTO: &[&str] = &[
        "dont", "not", "never", "cant", "cannot", "wont", "didnt", "doesnt", "shouldnt", "say",
        "says", "said", "saying", "called", "reads", "titled", "labeled", "labelled", "named",
        "when", "before", "after", "until", "do", "does", "did", "just", "lets", "it", "you",
        "ill", "well", "be",
    ];
    let Some(before) = i.checked_sub(1).map(|p| &toks[p]).filter(|t| !t.stops()) else {
        return false;
    };
    let low = before.low();
    // "Like that … scratch that", "do it, … new line" are ended.
    let ended = is(&low, &["that", "it", "you", "well", "do"]) && before.marked();
    !ended && low != "that" && (is(&low, UNFINISHED) || is(&low, INTO))
}

/// The sentence before `i` as a list: "We need a faster start, better names, and fewer clicks".
fn listed(toks: &[Tok], i: usize, numbered: bool) -> Option<Vec<Tok>> {
    // What comes right before a list's first thing.
    const HEADS: &[&str] = &[
        "need",
        "want",
        "add",
        "fix",
        "check",
        "update",
        "include",
        "have",
        "has",
        "are",
        "is",
        "remove",
        "try",
        "use",
        "support",
        "create",
        "write",
        "test",
        "show",
        "get",
        "like",
        "for",
        "following",
        "things",
        "change",
        "make",
        "rename",
        "delete",
        "review",
        "clean",
        "to",
    ];
    let i = i.checked_sub(1)?;
    let from = sentence(toks, i);
    let body = &toks[from..=i];
    // Where each thing starts: after a comma, with an "and" or "or" left out.
    let mut items: Vec<(usize, usize)> = Vec::new();
    let mut start = 0;
    let commas = body.iter().filter(|t| t.marks == ",").count();
    for (k, t) in body.iter().enumerate() {
        let joins = is(&t.low(), &["and", "or"]);
        let split = joins && k > start && (commas == 0 || k + 2 >= body.len());
        if split {
            items.push((start, k));
            start = k + 1;
        } else if joins && k == start {
            start = k + 1;
        } else if t.marks == "," {
            items.push((start, k + 1));
            start = k + 1;
        }
    }
    if start < body.len() {
        items.push((start, body.len()));
    }
    items.retain(|(a, b)| b > a);
    if items.len() < 2 {
        return None;
    }
    let (first, first_end) = items[0];
    let head = (first..first_end.saturating_sub(1))
        .find(|k| body[*k].marks == ":" || is(&body[*k].low(), HEADS));
    let mut out: Vec<Tok> = Vec::new();
    if let Some(h) = head {
        out.extend(body[..=h].iter().cloned());
        if let Some(last) = out.last_mut() {
            last.marks = ":".into();
        }
        items[0].0 = h + 1;
    }
    for (n, (a, b)) in items.into_iter().enumerate() {
        let mut item = body[a..b].to_vec();
        item[0].brk = if numbered {
            Break::Number(n + 1)
        } else {
            Break::Bullet
        };
        upper_first(&mut item[0]);
        if let Some(last) = item.last_mut()
            && (last.marks == "," || last.marks == ".")
        {
            last.marks.clear();
        }
        out.extend(item);
    }
    Some(out)
}

// Corrections.

/// Ways of taking back what was just said, and how it's sometimes heard.
const TAKEBACKS: &[&[&str]] = &[
    &["no", "wait"],
    &["no", "weight"],
    &["wait", "no"],
    &["actually", "no"],
    &["no", "sorry"],
    &["sorry", "no"],
    &["no", "actually"],
    &["or", "rather"],
    &["i", "mean"],
    &["sorry"],
    &["no"],
];

const PREPOSITIONS: &[&str] = &[
    "to", "in", "on", "at", "of", "for", "from", "with", "by", "under", "above", "below", "into",
    "after", "before",
];

/// Whether two words are of a kind, so one can take the other's place.
fn same_kind(a: &str, b: &str, names: &Names) -> bool {
    const KINDS: &[&[&str]] = &[
        &[
            "monday",
            "tuesday",
            "wednesday",
            "thursday",
            "friday",
            "saturday",
            "sunday",
            "today",
            "tomorrow",
            "tonight",
        ],
        &[
            "january",
            "february",
            "march",
            "april",
            "may",
            "june",
            "july",
            "august",
            "september",
            "october",
            "november",
            "december",
        ],
        &[
            "red", "blue", "green", "yellow", "orange", "purple", "pink", "black", "white", "gray",
            "grey", "brown", "teal", "amber",
        ],
        &["left", "right", "top", "bottom", "up", "down"],
        &[
            "small", "smaller", "large", "larger", "medium", "big", "bigger",
        ],
    ];
    let number = |w: &str| w.chars().next().is_some_and(|c| c.is_ascii_digit());
    KINDS.iter().any(|k| k.contains(&a) && k.contains(&b))
        || (number(a) && number(b))
        || (names.model(a).is_some() && names.model(b).is_some())
}

/// Follow a correction: "make the button red, no wait, make it blue" is "make the button blue".
/// Only where what's taken back is plain: the new words start like some of the old, or are of
/// the same kind (a day for a day). Otherwise all of it stays, "no wait" and all, for whoever
/// reads it to follow.
fn corrections(toks: &mut Vec<Tok>, names: &Names) {
    let mut words = lows(toks);
    let mut m = 1;
    while m < toks.len() {
        let marker = TAKEBACKS.iter().find(|t| {
            words[m..].len() > t.len() && words[m..m + t.len()].iter().zip(**t).all(|(a, b)| a == b)
        });
        let set_apart = toks[m - 1].marked() || starts(toks, m);
        let Some(marker) = marker.filter(|_| set_apart && toks[m].brk == Break::None) else {
            m += 1;
            continue;
        };
        let y = m + marker.len();
        // "No, wait for the build": waiting, not taking back.
        let waits = marker.last() == Some(&"wait")
            && is(&words[y], &["for", "until", "till", "a", "and", "to"]);
        let end = sentence_end(toks, y);
        let x = sentence(toks, m - 1);
        // "I tried again. No, it still crashes": a "no" after a full stop mostly answers.
        let answers = marker.len() == 1 && toks[m - 1].stops();
        // "Is it due Tuesday? No, Wednesday.": a question, and what it's answered.
        if toks[m - 1].stops()
            && is(&marker.join(" "), &["no", "actually no", "no actually"])
            && (toks[m - 1].marks.contains('?') || asks(&toks[x..m]))
        {
            m += 1;
            continue;
        }
        match taken_back(&toks[x..m], &toks[y..end], names, answers) {
            // A bare "no" or "sorry" needs a mark after it too: "no tests" isn't one.
            Some(keep) if !waits && (marker.len() > 1 || toks[y - 1].marked()) => {
                let first = x + keep.0;
                let skip = y + keep.1;
                let capital = first == x;
                toks.drain(first..skip);
                if let Some(t) = toks.get_mut(first) {
                    if capital {
                        upper_first(t);
                    } else {
                        lower_first(t);
                        if let Some(p) = first.checked_sub(1)
                            && toks[p].marks == ","
                        {
                            toks[p].marks.clear();
                        }
                    }
                }
                words = lows(toks);
                m = first.max(1);
            }
            _ => m += 1,
        }
    }
}

/// How `new` corrects `old`: how many of `old`'s words stay, and how many of `new`'s are left
/// out ("make it"). `None` when it isn't plain.
/// `answers`: only a thing for one of its kind, or a place for a place.
fn taken_back(old: &[Tok], new: &[Tok], names: &Names, answers: bool) -> Option<(usize, usize)> {
    let (x, y) = (lows(old), lows(new));
    let (first, last) = (y.first()?, x.last()?);
    // "…on Tuesday, I mean Wednesday."
    if (y.len() <= 2 || new[0].marked()) && same_kind(last, first, names) {
        return Some((x.len() - 1, 0));
    }
    let j = x.iter().rposition(|w| w == first)?;
    let tail = &x[j..];
    // The old words again with more after them: said on purpose.
    if y.len() >= tail.len() && y[..tail.len()] == *tail {
        return None;
    }
    if !answers && y.get(1).is_some_and(|w| w == "it") && tail.get(1).is_some_and(|w| w != "it") {
        // "make the button red … make it blue": the thing stays, what's said of it changes.
        let said = &y[2..];
        let k = said.len();
        if k == 0 || tail.len() < k + 3 {
            return None;
        }
        let thing = &tail[1..tail.len() - k];
        let plain_thing = thing.len() <= 4
            && is(
                &thing[0],
                &["the", "this", "that", "my", "our", "your", "a"],
            )
            && !thing.iter().any(|w| is(w, PREPOSITIONS));
        let fits = k == 1 || said[0] == tail[tail.len() - k];
        return (plain_thing && fits).then_some((x.len() - k, 2));
    }
    // "rename the preview function, no wait, the waveform function": one of a thing for another
    // of it.
    const WHICH: &[&str] = &["the", "a", "an", "this", "that", "my", "our", "your"];
    if !answers && is(first, WHICH) {
        let (n, m) = (y.len(), tail.len());
        let same_thing = (3..=5).contains(&n) && m.abs_diff(n) <= 1 && m > 1 && y[n - 1] == *last;
        return same_thing.then_some((j, 0));
    }
    if is(first, UNFINISHED) || is(first, PREPOSITIONS) {
        // "to the left, sorry, to the right": as long as each other, near enough.
        let close = y.len() <= tail.len() + 1 && tail.len() <= y.len() + 1 && y.len() >= 2;
        return (close && is(first, PREPOSITIONS)).then_some((j, 0));
    }
    const SUBJECTS: &[&str] = &[
        "it", "its", "you", "he", "she", "this", "that", "these", "those", "there", "theres",
        "what", "not", "no",
    ];
    if answers || is(first, SUBJECTS) {
        return None;
    }
    // "use the green icon, no wait, use the grey icon": from the same verb on.
    (y.len() >= 2 && tail.len() >= 2 && tail.len() <= y.len() + 3 && y.len() <= tail.len() + 6)
        .then_some((j, 0))
}

// Lists said as they come.

/// "First, … Second, … Third, …", each at the start of a thought, three or more (or two of "two
/// things"): a numbered list.
fn numbered(toks: &mut Vec<Tok>) {
    const NTH: &[&[&str]] = &[
        &["first", "firstly", "1st"],
        &["second", "secondly", "2nd"],
        &["third", "thirdly", "3rd"],
        &["fourth", "4th"],
        &["fifth", "5th"],
        &["sixth", "6th"],
    ];
    let words = lows(toks);
    // "The first test" and "at first" are no list: it starts a thought, or has a comma after it.
    let heads = |i: usize, nth: usize| {
        is(&words[i], NTH[nth])
            && i + 1 < words.len()
            && (i == 0
                || !is(
                    &words[i - 1],
                    &["the", "a", "my", "at", "our", "this", "every"],
                ))
            && (starts(toks, i) || toks[i - 1].marked())
            && !is(&words[i + 1], &["of", "time", "one", "and"])
    };
    let mut at = Vec::new();
    let mut from = 0;
    for nth in 0..NTH.len() {
        match (from..words.len()).find(|i| heads(*i, nth)) {
            Some(i) => {
                at.push(i);
                from = i + 2;
            }
            None => break,
        }
    }
    let two = at.first().is_some_and(|a| {
        words[..*a]
            .iter()
            .any(|w| w == "two" || w == "2" || w == "couple")
    });
    if at.len() < 3 && !(at.len() == 2 && two) {
        return;
    }
    let end = at.last().map_or(toks.len(), |i| sentence_end(toks, *i));
    if let Some(next) = toks.get_mut(end)
        && next.brk == Break::None
    {
        next.brk = Break::Paragraph;
    }
    if let Some(p) = at[0].checked_sub(1)
        && !toks[p].stops()
    {
        toks[p].marks = ":".into();
    }
    for (n, i) in at.iter().enumerate().rev() {
        let until = at.get(n + 1).copied().unwrap_or(end);
        // The last word before the next one ends its thing.
        let last = until.min(toks.len()) - 1;
        if n + 1 < at.len()
            && let Some(t) = toks.get_mut(last)
            && !t.stops()
        {
            t.marks = ".".into();
        }
        toks.remove(*i);
        if let Some(t) = toks.get_mut(*i) {
            t.brk = Break::Number(n + 1);
            upper_first(t);
        }
    }
}

/// "Is it faster", "why does the list jump": a sentence only a question is built like. "How it
/// works" and "did that yesterday" aren't.
fn asks(toks: &[Tok]) -> bool {
    const VERBS: &[&str] = &[
        "is", "are", "was", "does", "do", "did", "can", "could", "would",
    ];
    const SOMEONE: &[&str] = &["i", "you", "we", "they", "he", "she"];
    const SOMETHING: &[&str] = &[
        "it", "this", "that", "these", "those", "the", "there", "my", "your", "our", "its",
        "their", "any",
    ];
    let toks = match toks {
        [first, rest @ ..] if is(&first.low(), &["why", "how", "where"]) => rest,
        _ => toks,
    };
    let [verb, who, _, ..] = toks else {
        return false;
    };
    let (verb, someone) = (verb.low(), is(&who.low(), SOMEONE));
    let something = who.fixed || is(&who.low(), SOMETHING);
    is(&verb, VERBS) && (someone || something && !is(&verb, &["did", "do"]))
}

/// Capitals where sentences start, a stop at the end, and a question mark where one was asked.
fn finish(toks: &mut [Tok]) {
    let command = toks.first().is_some_and(|t| t.core.starts_with('/'));
    for i in 0..toks.len() {
        let first =
            i == 0 || toks[i].brk != Break::None || toks[i - 1].stops() && toks[i - 1].marks != ":";
        if first && !toks[i].core.contains(['/', '-', '.', '_']) {
            upper_first(&mut toks[i]);
        }
    }
    let listed = toks
        .iter()
        .rev()
        .find(|t| t.brk != Break::None)
        .is_some_and(|t| t.brk == Break::Bullet);
    let bare = toks.len() == 1 && (command || toks[0].fixed);
    if let Some(last) = toks.last_mut()
        && !listed
        && !bare
        && is(&last.marks, &["", ","])
    {
        last.marks = ".".into();
    }
    let mut from = 0;
    while from < toks.len() {
        let to = sentence_end(toks, from);
        if toks[to - 1].marks == "." && asks(&toks[from..to]) {
            toks[to - 1].marks = "?".into();
        }
        from = to;
    }
}

/// Every word of `written` was said in `raw` (as one word or a few in a row), or is a name
/// (`names`) or a list's number. And every word of `raw` is there still, spelled as it was, but
/// for hesitation and what was said twice in a row, unless the take takes something back or asks
/// for something. What the tests hold every take to.
#[cfg(any(test, feature = "test-support"))]
pub fn nothing_is_added(raw: &str, written: &str, names: &Names) -> Result<(), String> {
    let toks = split(&raw.into());
    let said: Vec<String> = lows(&toks)
        .into_iter()
        .filter(|w| !is(w, &["", "dot"]))
        .collect();
    let named = |w: &str| {
        names
            .iter()
            .any(|n| plain(&n.shown) == w || spoken(&n.shown).concat() == w)
    };
    let heard = |w: &str| {
        (0..said.len())
            .any(|a| (1..=4).any(|n| said.get(a..a + n).is_some_and(|r| r.concat() == w)))
    };
    let mut from_names = 0;
    for word in written.split_whitespace() {
        let w = plain(word);
        let list = word.trim_end_matches('.').parse::<usize>().is_ok() && word.ends_with('.');
        if !(w.is_empty() || list || named(&w) || heard(&w)) {
            return Err(format!("{word:?} wasn't said in {raw:?}"));
        }
        // A name stands for up to five words that weren't heard as it.
        from_names += if named(&w) && !heard(&w) { 5 } else { 0 };
    }
    let words = lows(&toks);
    let phrase = |p: &[&str]| words.windows(p.len()).any(|w| w == p);
    let asked = (0..words.len())
        .any(|i| (i + 1..=words.len().min(i + 6)).any(|end| command(&words[i..end]).is_some()));
    let taken = TAKEBACKS.iter().any(|t| phrase(t)) || phrase(&["first"]) || phrase(&["send"]);
    if asked || taken {
        return Ok(());
    }
    let spelled: Vec<String> = toks.iter().map(Tok::spelled).collect();
    let mut left: Vec<String> = split(&written.into()).iter().map(Tok::spelled).collect();
    let mut lost = Vec::new();
    for (i, word) in spelled.iter().enumerate() {
        let twice = (1..=7).any(|n| {
            (i.saturating_sub(n - 1)..=i).any(|a| {
                let (x, y) = (spelled.get(a..a + n), spelled.get(a + n..a + 2 * n));
                x.is_some() && x == y
            }) || (0..n).any(|k| {
                // Its other half: the words before it are the same ones.
                let a = (i + k + 1).checked_sub(2 * n);
                let (x, y) = (
                    a.and_then(|a| spelled.get(a..a + n)),
                    a.and_then(|a| spelled.get(a + n..a + 2 * n)),
                );
                x.is_some() && x == y
            })
        });
        // "R S": letters said one by one.
        let letters = words[i].len() == 1
            && [(i.wrapping_sub(1), i), (i, i + 1)]
                .into_iter()
                .any(|(a, b)| {
                    let (Some(a), Some(b)) = (words.get(a), words.get(b)) else {
                        return false;
                    };
                    b.len() == 1 && left.iter().any(|w| plain(w).contains(&format!("{a}{b}")))
                });
        // Joined to the words beside it, it's in one of the written ones.
        let place = left
            .iter()
            .position(|w| w == word)
            .or_else(|| left.iter().position(|w| plain(w).contains(&words[i])));
        match place {
            Some(at) if left[at] == *word => {
                left.remove(at);
            }
            Some(_) if words[i].len() > 1 && !twice => {}
            _ if twice
                || letters
                || is(&words[i], FILLERS)
                || is(&words[i], &["ah", "", "dot", "dash", "slash"]) => {}
            _ => lost.push(word.clone()),
        }
    }
    if lost.len() > from_names {
        return Err(format!("{lost:?} of {raw:?} isn't in {written:?}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::names::Kind;

    fn names() -> Names {
        let mut n = Names::new();
        for f in ["voice.rs", "composer.rs", "Cargo.toml", "AGENTS.md"] {
            n.add(Kind::File, f);
        }
        n.add(Kind::Package, "trek-dictate");
        n.add(Kind::Package, "trek-words");
        n.add(Kind::Symbol, "insert_dictated");
        n.add(Kind::Symbol, "open_settings");
        n.add(Kind::Symbol, "WorkspaceEvent");
        n.add(Kind::Model, "Opus");
        n.add(Kind::Model, "Haiku");
        n.add(Kind::Command, "plan");
        n.add(Kind::Command, "compact");
        n
    }

    /// A short pause, two ordinary ones and a long one: none changes what a take means.
    const LONG: [f32; 4] = [0.3, 0.5, 0.7, 1.2];

    /// `text` with its pauses as `|` (half a second), as Apple's recognizers are heard.
    fn heard(text: &str) -> Said {
        paused(text, 0.5)
    }

    /// The same, each pause `secs` long.
    fn paused(text: &str, secs: f32) -> Said {
        let mut said = Said {
            pauses: Some(Vec::new()),
            ..Default::default()
        };
        let mut pause = false;
        for w in text.split_whitespace() {
            if w == "|" {
                pause = true;
                continue;
            }
            if !said.text.is_empty() {
                said.text.push(' ');
            }
            if std::mem::take(&mut pause) {
                let at = said.text.len();
                said.pauses.get_or_insert_default().push((at, secs));
            }
            said.text.push_str(w);
        }
        said
    }

    fn check(cases: &[(&str, &str)]) {
        for ((raw, want), secs) in cases.iter().flat_map(|c| LONG.map(|secs| (c, secs))) {
            let said = paused(raw, secs);
            let got = write(&said, &names());
            assert_eq!(got.text, *want, "from {raw:?}, {secs} s");
            assert!(!got.send, "{raw:?}");
            nothing_is_added(&said.text, &got.text, &names()).unwrap();
        }
    }

    /// Each goes in as it was said, and nothing is sent.
    fn stays(raws: &[&str]) {
        for (raw, secs) in raws.iter().flat_map(|r| LONG.map(|secs| (r, secs))) {
            let said = paused(raw, secs);
            let got = write(&said, &names());
            let want = (said.text.as_str(), false);
            assert_eq!((got.text.as_str(), got.send), want, "{raw:?}, {secs} s");
        }
    }

    #[test]
    fn hesitation_goes_and_meaning_stays() {
        check(&[
            (
                "Um, | can you, uh, | check why the, the sidebar flickers?",
                "Can you check why the sidebar flickers?",
            ),
            (
                "Yesterday and, um, | it feels slow.",
                "Yesterday and it feels slow.",
            ),
            ("If it fails, um, try again.", "If it fails, try again."),
            (
                "I can't log in. | Um, the page is blank.",
                "I can't log in. The page is blank.",
            ),
            (
                "I think we should. | I think we should split this file in two.",
                "I think we should split this file in two.",
            ),
            (
                "I know that that test is slow.",
                "I know that that test is slow.",
            ),
            ("It was very, very slow.", "It was very, very slow."),
            (
                "Run the tests. | Run the tests again.",
                "Run the tests. Run the tests again.",
            ),
        ]);
    }

    /// Words that look like hesitation, a stutter, a correction or a command, and aren't.
    #[test]
    fn what_was_meant_is_all_there() {
        stays(&[
            "I think it's its own problem.",
            "I think its it's own problem.",
            "We were, we're sure of it.",
            "Is it due Tuesday? No, Wednesday.",
            "Is it due Tuesday? | Actually, no, Wednesday.",
            "Scratch everything. | Start over with a new plan.",
            "Scratch everything.",
            "Scratch it all.",
            "Update the ER diagram.",
            "Set the gap to 5 mm.",
            "Turn it on on startup.",
            "What this is is a race condition.",
            "Log in in Safari.",
            "I tried it again. No, it still crashes.",
            "Is it done? No, it failed.",
            "Meet at 3 p.m. on Tuesday.",
            "Use a tool, e.g. ripgrep, for that.",
            "Make the red dot go away.",
            "The new one — that's faster.",
            "Write the email but don't | send it.",
            "The button should say | send message.",
            "The error is on the | next line.",
            "Show it when they | send it.",
        ]);
        let lost = nothing_is_added("It's its own problem.", "It's own problem.", &names());
        assert!(lost.is_err(), "a word gone is noticed");
        assert!(nothing_is_added("Fix the old test.", "Fix the test.", &names()).is_err());
    }

    #[test]
    fn a_question_ends_as_one() {
        check(&[
            (
                "is it faster than the old one",
                "Is it faster than the old one?",
            ),
            (
                "The list jumps. Why does the list jump.",
                "The list jumps. Why does the list jump?",
            ),
            ("Can you check the tests.", "Can you check the tests?"),
            (
                "is opus faster than haiku for this.",
                "Is Opus faster than Haiku for this?",
            ),
            (
                "Did that yesterday. This is how it works.",
                "Did that yesterday. This is how it works.",
            ),
            ("Do the tests first.", "Do the tests first."),
            ("How it works is fine.", "How it works is fine."),
        ]);
    }

    #[test]
    fn a_correction_replaces_what_it_corrects() {
        check(&[
            (
                "Make the button red. | No weight. Make it blue.",
                "Make the button blue.",
            ),
            (
                "Make the button red, | no wait, make it blue.",
                "Make the button blue.",
            ),
            (
                "Send the report on Tuesday. | I mean Wednesday.",
                "Send the report on Wednesday.",
            ),
            (
                "Use the green icon, | no wait, use the gray icon.",
                "Use the gray icon.",
            ),
            (
                "Move it to the left. | Sorry, to the right.",
                "Move it to the right.",
            ),
            ("Use Opus, | no, Haiku.", "Use Haiku."),
            (
                "It is due Tuesday. | No, Wednesday.",
                "It is due Wednesday.",
            ),
            (
                "Rename the preview function, | no wait, the waveform function.",
                "Rename the waveform function.",
            ),
        ]);
    }

    #[test]
    fn words_that_only_look_like_a_correction_stay() {
        stays(&[
            "I mean it, don't touch the release script.",
            "No, wait for the build before you merge.",
            "Fix it for Tuesday. | No, wait for the build.",
            "Sorry, I closed the wrong window.",
            "Open the settings page. | Sorry, the settings page is broken.",
            "Make the header stick to the top, | no wait, make it blue.",
            "There are no tests, | sorry, I looked twice.",
            "Open the settings page, | no wait, the build is still running.",
            "Did you check the first test? | No, the second test.",
            "It says no, and I mean no.",
        ]);
    }

    #[test]
    fn a_command_said_by_itself_is_done() {
        check(&[
            (
                "First paragraph is about speed. | New line. | Second is about names.",
                "First paragraph is about speed.\nSecond is about names.",
            ),
            (
                "The start is slow. | New paragraph. | The names are wrong too.",
                "The start is slow.\n\nThe names are wrong too.",
            ),
            (
                "Delete the old tests, | scratch that, | keep the old tests.",
                "Keep the old tests.",
            ),
            (
                "The color should change. | Make it orange. | Scratch that. | Make it green.",
                "The color should change. Make it green.",
            ),
            (
                "We need a faster start, better names, and fewer clicks. | Make that a list.",
                "We need:\n- A faster start\n- Better names\n- Fewer clicks",
            ),
            (
                "Check the icons, the spacing, and the hover states | make that a list.",
                "Check:\n- The icons\n- The spacing\n- The hover states",
            ),
            (
                "Three things: first, fix the crash. | Second, update the docs. | Third, tag a beta.",
                "Three things:\n1. Fix the crash.\n2. Update the docs.\n3. Tag a beta.",
            ),
            (
                "First, read the log | second find the crash | third write a test for it.",
                "1. Read the log.\n2. Find the crash.\n3. Write a test for it.",
            ),
        ]);
    }

    #[test]
    fn the_same_words_in_a_sentence_are_words() {
        stays(&[
            "Add a new line at the end of the file.",
            "Build it from scratch, that is easier.",
            "When the user says send it, show a short countdown.",
            "Write the email but don't send it.",
            "The first test is slow and the second one is flaky.",
            "There's an old folder. | Delete that.",
            "The menu is a grid. | Make it a list.",
            "Fix the bug. | Make that a list.",
            "New line?",
            "Rename all the composer files.",
            "Delete the migration files.",
        ]);
    }

    #[test]
    fn send_it_sends_after_a_finished_sentence_and_a_pause() {
        for (raw, want) in [
            (
                "Fix the failing test in the sidebar. | Send it.",
                "Fix the failing test in the sidebar.",
            ),
            ("Why is it slow? | Send it", "Why is it slow?"),
            (
                "Um, | rename it to blue. | Send message.",
                "Rename it to blue.",
            ),
            (
                "Rerun the checks. | Okay. | Send the message.",
                "Rerun the checks. Okay.",
            ),
            ("Send it.", ""),
            ("Send message", ""),
        ] {
            for secs in LONG {
                let got = write(&paused(raw, secs), &names());
                assert_eq!((got.text.as_str(), got.send), (want, true), "{raw:?}");
            }
        }
    }

    /// An agent can run commands: a message nobody meant to send mustn't go.
    #[test]
    fn send_it_said_any_other_way_is_words() {
        for raw in [
            "Write it but don't actually | send it.",
            "Write it but don't. | Send it.",
            "Write it but don\u{2019}t. | Send it.",
            "Write the email but don't, um, | send it.",
            "Draft a reply to the customer | and send it.",
            "Draft a reply to the customer. | And send it.",
            "Draft a reply to the customer and. | Send it.",
            "Then press | send message.",
            "Then press. | Send message.",
            "The button should say: | send it.",
            "Show me the draft before you | send it.",
            "Show me the draft before you. | Send it.",
            "Fix the test, | send it.",
            "Fix the test | send it.",
            "Fix the test. Send it.",
            "Fix the test. | Now send it.",
            "Fix the test. | Okay, send it.",
            "Fix the test. | Actually, send it.",
            "Fix the test. | No, send it.",
            "Fix the test. | Um, send it.",
            "Fix the test. | Send that.",
            "Fix the test. | Send | it.",
            "Fix the test. | Send it?",
            "Fix the test. | \"Send it.\"",
            "Never do it by hand. | Send it.",
            "Wait for the build. | Send it.",
            "Draft it and ask me first. | Send it.",
            "If the tests pass, tag it. | Send it.",
            "Tell me when it is done. | Send it.",
            "Hold it until Monday. | Okay. | Send it.",
            "Okay. | Send it.",
            "Finish the email. | Send it. | Then close the tab.",
        ] {
            for secs in LONG {
                let got = write(&paused(raw, secs), &names());
                assert!(!got.send, "{raw:?}, {secs} s");
                assert!(got.text.to_lowercase().contains("send"), "{}", got.text);
            }
        }
    }

    #[test]
    fn what_is_typed_goes_with_a_take_of_only_send_it() {
        assert!(may_send("fix the test") && may_send("Is it slow?"));
        for typed in [
            "",
            "Draft it and",
            "Write it but don't",
            "Label it:",
            "First,",
            "Then press",
            "Ask me before you",
        ] {
            assert!(!may_send(typed), "{typed:?}");
        }
    }

    /// Where a recognizer doesn't say when words were heard (Whisper), stops are all there is:
    /// enough for a line break, not to send.
    #[test]
    fn without_pauses_a_command_needs_a_stop_either_side() {
        let go = |raw: &str| write(&raw.into(), &names());
        assert_eq!(
            go("One thing. New line. Another.").text,
            "One thing.\nAnother."
        );
        assert!(!go("Fix the test. Send it.").send);
        assert!(go("Send it.").send);
        let words = write_words(&heard("Fix the test. | Send it."), &names());
        assert_eq!(words, "Fix the test. Send it.", "nothing to send there");
    }

    #[test]
    fn code_is_written_as_code() {
        check(&[
            (
                "Open voice.gs and rename the preview function.",
                "Open voice.rs and rename the preview function.",
            ),
            (
                "Open voice dot R S and close it.",
                "Open voice.rs and close it.",
            ),
            (
                "Bump the version in cargo.toml.",
                "Bump the version in Cargo.toml.",
            ),
            (
                "Call the insert dictated function after the take ends.",
                "Call the insert_dictated function after the take ends.",
            ),
            (
                "The bug is in the trek dictate crate, not in trek words.",
                "The bug is in the trek-dictate crate, not in trek-words.",
            ),
            (
                "The workspace event Enum needs a new case.",
                "The WorkspaceEvent Enum needs a new case.",
            ),
            (
                "Run cargo test dash dash work space.",
                "Run cargo test --workspace.",
            ),
            (
                "Pass – – release to the build.",
                "Pass --release to the build.",
            ),
            (
                "Slash plan add a settings page.",
                "/plan add a settings page.",
            ),
            ("Slash compact.", "/compact"),
            (
                "Is haiku faster than opus for this?",
                "Is Haiku faster than Opus for this?",
            ),
            ("It works on windows.", "It works on Windows."),
            ("The api returns json.", "The API returns JSON."),
        ]);
    }

    #[test]
    fn ordinary_words_are_not_taken_for_names() {
        for raw in [
            "Open settings and look around.",
            "Write a haiku about trees.",
            "It draws on windows that are hidden.",
            "Look at example.com for the docs.",
            "He said slash and burn.",
        ] {
            assert_eq!(write(&heard(raw), &names()).text, raw);
        }
    }

    #[test]
    fn another_language_is_left_alone() {
        let mut said = heard("Nein, um acht Uhr. | Send it.");
        said.foreign = true;
        let got = write(&said, &names());
        assert_eq!((got.text, got.send), (said.text, false));
    }

    #[test]
    fn a_take_of_nothing_but_noise_is_nothing_more() {
        assert_eq!(write(&heard(""), &names()).text, "");
        assert_eq!(write(&heard("um"), &names()).text, "Um.");
        write(&heard("... , um uh ."), &names());
    }
}
