//! The names a project uses, so dictation can write them as the project does: `voice.rs`, not
//! "voice dot RS"; `ensure_permission`, not "ensure permission". The composer collects them (its
//! files, the branch, the agents and models, what the thread has been talking about), most
//! likely first.
//!
//! Two things use them: a recognizer that takes hints gets the first of them (`hints`), and what
//! any recognizer wrote is looked over for the rest (`find`). A name is put in only where the
//! speaker plainly meant one: beside a word that says so ("the … function", "… branch"), or
//! written as a file already ("composer.s"). "Open settings" stays two words though the project
//! has an `open_settings`.

use std::collections::HashMap;

/// What a name is of, which decides the words that point to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// A file, by its own name: `Cargo.toml`.
    File,
    /// A crate, package or folder: `trek-core`.
    Package,
    /// A function, type or variable: `ensure_permission`.
    Symbol,
    Branch,
    /// An agent or a model: `Opus`.
    Model,
    /// A slash command, without its slash: `plan`.
    Command,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Name {
    pub kind: Kind,
    /// As the project writes it.
    pub shown: String,
    /// Its letters and digits alone, lowercase: how it's compared with what was heard.
    plain: String,
    /// How many words it's said in: `insert_dictated` is two.
    parts: usize,
    /// The same of a file without its ending, as it's said beside "file": `linux_input.rs` is
    /// "linux input". Any other name's are its own.
    stem: String,
    stem_parts: usize,
}

/// The names to listen for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Names {
    all: Vec<Name>,
    /// Where each is in `all`, as the project writes it: a big project has thousands of files.
    at: HashMap<String, usize>,
    /// Which are agents and models.
    models: Vec<usize>,
}

/// Names a hinting recognizer is given at most: past this Apple's gains nothing and starts
/// hearing names in ordinary words.
pub const HINTS: usize = 100;

/// Letters and digits alone, lowercase.
pub fn plain(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// The words a name is said in: split at anything but letters and digits, and at a capital
/// after a small letter.
pub fn spoken(name: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut small = false;
    let mut open = false;
    for c in name.chars() {
        if !c.is_alphanumeric() {
            open = false;
            small = false;
            continue;
        }
        if !open || (small && c.is_uppercase()) {
            out.push(String::new());
            open = true;
        }
        small = c.is_lowercase() || c.is_numeric();
        if let Some(last) = out.last_mut() {
            last.extend(c.to_lowercase());
        }
    }
    out
}

/// Words of a name that say what it does, or which of two it is: said, they were meant.
const TELLING: &[&str] = &[
    "get", "set", "add", "remove", "delete", "open", "close", "start", "stop", "show", "hide",
    "push", "pop", "read", "write", "load", "save", "min", "max", "left", "right", "first", "last",
    "next", "prev", "previous", "begin", "end", "up", "down", "in", "out", "on", "off", "to",
    "from", "old", "new", "send", "receive", "enable", "disable", "before", "after", "input",
    "output", "row", "column", "is", "has", "can", "not", "no",
];

/// What turns a word into its opposite, or another.
const TURNS: &[&str] = &[
    "un", "dis", "de", "re", "non", "in", "im", "pre", "post", "sub",
];

/// Whether what was said (`said`) and a name (`real`) are near in letters and apart in meaning:
/// "mute thread" and `unmute_thread`, "get value" and `set_value`.
fn apart(said: &[String], real: &[String]) -> bool {
    let turned = |a: &str, b: &str| {
        TURNS
            .iter()
            .any(|t| a.strip_prefix(t) == Some(b) || b.strip_prefix(t) == Some(a))
    };
    let (a, b) = (said.concat(), real.concat());
    a != b
        && (turned(&a, &b)
            || said.len() == real.len() && said.iter().zip(real).any(|(a, b)| turned(a, b))
            || said
                .iter()
                .any(|w| TELLING.contains(&w.as_str()) && !real.contains(w)))
}

/// How alike two plain names are, 0 to 1: the letters that needn't change.
pub fn alike(a: &str, b: &str) -> f32 {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let longest = a.len().max(b.len());
    if longest == 0 {
        return 0.;
    }
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let change = diagonal + usize::from(x != y);
            diagonal = row[j + 1];
            row[j + 1] = change.min(row[j] + 1).min(row[j + 1] + 1);
        }
    }
    1. - row[b.len()] as f32 / longest as f32
}

/// Extensions people say after "dot": one heard as any of these is taken as said.
pub const EXTENSIONS: &[&str] = &[
    "rs", "ts", "js", "tsx", "jsx", "mjs", "py", "md", "mdx", "toml", "json", "jsonl", "yml",
    "yaml", "swift", "html", "css", "scss", "go", "c", "h", "cpp", "hpp", "java", "kt", "rb", "sh",
    "zsh", "txt", "lock", "sql", "svg", "png", "jpg", "pdf", "csv", "xml", "env", "vue", "php",
];

impl Kind {
    /// The words that, beside a name, say it's one.
    fn cues(self) -> &'static [&'static str] {
        match self {
            // Not "files": "all the composer files" are more than one.
            Kind::File => &["file"],
            Kind::Package => &[
                "crate",
                "crates",
                "package",
                "packages",
                "folder",
                "directory",
                "module",
                "repo",
                "library",
                "app",
            ],
            Kind::Symbol => &[
                "function",
                "functions",
                "method",
                "methods",
                "struct",
                "enum",
                "type",
                "trait",
                "class",
                "variable",
                "constant",
                "field",
                "interface",
                "component",
                "hook",
                "macro",
                "module",
            ],
            Kind::Branch => &[
                "branch", "rebase", "merge", "checkout", "onto", "origin", "against",
            ],
            Kind::Model | Kind::Command => &[],
        }
    }
}

impl Names {
    pub fn new() -> Names {
        Names::default()
    }

    /// Add a name, unless it's there already.
    pub fn add(&mut self, kind: Kind, shown: &str) {
        let shown = shown.trim();
        let stem = match shown.rsplit_once('.') {
            Some((stem, _)) if kind == Kind::File && !stem.is_empty() => stem,
            _ => shown,
        };
        let name = Name {
            kind,
            plain: plain(shown),
            parts: spoken(shown).len(),
            stem: plain(stem),
            stem_parts: spoken(stem).len(),
            shown: shown.to_string(),
        };
        if name.plain.len() < 2 || self.at.contains_key(shown) {
            return;
        }
        self.at.insert(shown.to_string(), self.all.len());
        if kind == Kind::Model {
            self.models.push(self.all.len());
        }
        self.all.push(name);
    }

    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Name> {
        self.all.iter()
    }

    /// The names a recognizer is told to listen for: those it wouldn't write by itself.
    pub fn hints(&self) -> Vec<String> {
        self.all
            .iter()
            .filter(|n| n.kind != Kind::Command)
            .filter(|n| n.parts > 1 || n.shown.chars().any(char::is_uppercase))
            .take(HINTS)
            .map(|n| n.shown.clone())
            .collect()
    }

    /// The name written exactly so.
    pub fn exact(&self, shown: &str) -> Option<&Name> {
        self.all.get(*self.at.get(shown)?)
    }

    /// The slash command said as `words` (their plain form): the longest that `words` starts
    /// with, and how many words it took.
    pub fn command(&self, words: &[String]) -> Option<(&str, usize)> {
        (1..=words.len().min(4)).rev().find_map(|n| {
            let said = words[..n].concat();
            self.all
                .iter()
                .find(|c| c.kind == Kind::Command && c.plain == said)
                .map(|c| (c.shown.as_str(), n))
        })
    }

    /// An agent or model called exactly `word`, whatever its capitals.
    pub fn model(&self, word: &str) -> Option<&str> {
        let word = plain(word);
        self.models
            .iter()
            .map(|i| &self.all[*i])
            .find(|n| n.parts == 1 && n.plain == word)
            .map(|n| n.shown.as_str())
    }

    /// The project's file for something heard as one: `composer.s` is `composer.rs` where that's
    /// the only file it could be. A name with an extension of its own ("composer.js") stays: it
    /// may be about to be made.
    pub fn file(&self, heard: &str) -> Option<&str> {
        let (stem, ext) = heard.rsplit_once('.')?;
        if stem.is_empty() || ext.is_empty() || !ext.chars().all(char::is_alphanumeric) {
            return None;
        }
        let ext = ext.to_lowercase();
        let said = spoken(stem);
        let stem = plain(stem);
        let mut best: Option<(f32, &str)> = None;
        let mut tied = false;
        for n in self.all.iter().filter(|n| n.kind == Kind::File) {
            let Some((s, e)) = n.shown.rsplit_once('.') else {
                continue;
            };
            let e = e.to_lowercase();
            let real = &n.stem;
            // "voices.rs" beside "voice.rs", "step2.rs" beside "step1.rs": another file.
            let digits = |s: &str| s.chars().filter(char::is_ascii_digit).collect::<String>();
            let plural = *real == format!("{stem}s");
            let another = *real != stem
                && (real.starts_with(&stem) && !plural
                    || stem.starts_with(real.as_str())
                    || digits(real) != digits(&stem));
            let near = if another { 0. } else { alike(real, &stem) };
            // "login.ts" is no `logic.ts`: one letter in a short name is another name.
            let misheard = near >= 0.85 && stem.len() >= 7 && !apart(&said, &spoken(s));
            let known = EXTENSIONS.contains(&ext.as_str());
            let score = match () {
                _ if known && e != ext => continue,
                _ if known && (near == 1. || plural || misheard) => near,
                // Not an extension anyone uses: misheard, if it's close to the real one.
                _ if !known && near == 1. && alike(&e, &ext) >= 0.25 => 0.5 + alike(&e, &ext) / 2.,
                _ => continue,
            };
            match best {
                Some((b, shown)) if score == b && shown != n.shown => tied = true,
                Some((b, _)) if score <= b => {}
                _ => {
                    best = Some((score, &n.shown));
                    tied = false;
                }
            }
        }
        best.filter(|_| !tied).map(|(_, shown)| shown)
    }

    /// Whether `cue` points to a name beside it.
    pub fn points(cue: &str) -> bool {
        [Kind::File, Kind::Package, Kind::Symbol, Kind::Branch]
            .iter()
            .any(|k| k.cues().contains(&cue))
    }

    /// The name said right before or after `cue` ("the ensure permission function", "branch
    /// better dictation"): which words of the `before` (or `after`) it took, counted from the
    /// cue, and the name. A name one word long is left alone: "the settings file" is a file, and
    /// a file's ending is no word of it unless it's said ("the cargo toml file"). Where two names
    /// fit as well, it could be either: nothing.
    pub fn beside(&self, cue: &str, before: &[String], after: &[String]) -> Option<Found<'_>> {
        let cue = cue.to_lowercase();
        let mut best: Option<Found> = None;
        let mut tied = false;
        let named = self.all.iter().filter(|n| n.parts > 1);
        // Each as it's said, and a file with its ending too.
        let ways = named.flat_map(|n| {
            let whole = (n.kind == Kind::File).then_some((n, &n.plain, n.parts, true));
            let stem = (n.stem_parts > 1).then_some((n, &n.stem, n.stem_parts, false));
            stem.into_iter().chain(whole)
        });
        for (n, name, parts, exactly) in ways {
            if !n.kind.cues().contains(&cue.as_str()) {
                continue;
            }
            for take in parts.saturating_sub(1).max(1)..=parts + 1 {
                let spans = [
                    (before.len() >= take).then(|| (true, &before[before.len() - take..])),
                    (after.len() >= take).then(|| (false, &after[..take])),
                ];
                for (is_before, words) in spans.into_iter().flatten() {
                    // Too long or too short to be near enough, whatever its letters.
                    let (long, real) = (words.iter().map(String::len).sum(), name.len());
                    if usize::abs_diff(long, real) * 4 > long.max(real) {
                        continue;
                    }
                    let said = words.concat();
                    let near = alike(&said, name);
                    let enough = if exactly || name.len() < 7 { 1. } else { 0.77 };
                    // "the trek core crate": an article is never part of the name.
                    if near < enough || matches!(words[0].as_str(), "the" | "a" | "an" | "this") {
                        continue;
                    }
                    let mut real = spoken(&n.shown);
                    real.truncate(parts);
                    if apart(words, &real) {
                        continue;
                    }
                    if best
                        .as_ref()
                        .is_some_and(|b| near == b.near && b.shown != n.shown)
                    {
                        tied = true;
                    }
                    if best.as_ref().is_none_or(|b| near > b.near) {
                        tied = false;
                        best = Some(Found {
                            shown: &n.shown,
                            before: is_before,
                            words: take,
                            near,
                        });
                    }
                }
            }
        }
        best.filter(|_| !tied)
    }

    /// A name of several words said word for word, from `words`' start: for a sentence that has
    /// already named something of the project's.
    pub fn said(&self, words: &[String]) -> Option<(&str, usize)> {
        self.all
            .iter()
            .filter(|n| n.parts > 1 && !matches!(n.kind, Kind::Model | Kind::Command | Kind::File))
            .filter(|n| {
                words
                    .first()
                    .is_some_and(|w| n.plain.starts_with(w.as_str()))
            })
            .filter(|n| words.len() >= n.parts && words[..n.parts].concat() == n.plain)
            .max_by_key(|n| n.parts)
            .map(|n| (n.shown.as_str(), n.parts))
    }
}

/// A name found beside a word that points to it.
#[derive(Clone, Debug, PartialEq)]
pub struct Found<'a> {
    pub shown: &'a str,
    /// In the words before the cue, else after it.
    pub before: bool,
    /// How many words it was said in.
    pub words: usize,
    near: f32,
}

/// Names worth hearing in `text` (a thread's last messages): what's in backticks or written as
/// code is (`ensure_permission`, `WorkspaceEvent`, `trek-core`), latest first.
pub fn mentioned(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for word in text
        .split(|c: char| c.is_whitespace() || "`\"'(),;[]{}<>*=&|".contains(c))
        .rev()
    {
        let word = word
            .trim_matches(|c: char| !c.is_alphanumeric() && c != '_')
            .trim_end_matches("()");
        // A path is said by its last part, a Rust path by its last name.
        let word = word.rsplit("::").next().unwrap_or(word);
        let word = word.rsplit('/').next().unwrap_or(word);
        let inside = word.get(1..).unwrap_or("");
        let joined = word.contains('_')
            || (word.contains('.') && word.rsplit('.').next().is_some_and(is_extension))
            || (inside.chars().any(char::is_uppercase) && word.chars().any(char::is_lowercase));
        if joined
            && word.len() <= 48
            && word.chars().any(char::is_alphabetic)
            && !out.iter().any(|w| w == word)
        {
            out.push(word.to_string());
        }
    }
    out
}

fn is_extension(ext: &str) -> bool {
    EXTENSIONS.contains(&ext.to_lowercase().as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names() -> Names {
        let mut n = Names::new();
        for f in [
            "composer.rs",
            "Cargo.toml",
            "AGENTS.md",
            "Speech.swift",
            "lib.rs",
        ] {
            n.add(Kind::File, f);
        }
        n.add(Kind::Package, "trek-core");
        n.add(Kind::Symbol, "ensure_permission");
        n.add(Kind::Symbol, "WorkspaceEvent");
        n.add(Kind::Branch, "trek/better-dictation");
        n.add(Kind::Model, "Opus");
        n.add(Kind::Command, "code-review");
        n
    }

    fn words(s: &str) -> Vec<String> {
        s.split(' ').map(plain).collect()
    }

    #[test]
    fn a_name_is_said_in_its_words() {
        assert_eq!(
            spoken("trek/better-dictation"),
            ["trek", "better", "dictation"]
        );
        assert_eq!(spoken("WorkspaceEvent"), ["workspace", "event"]);
        assert_eq!(spoken("insert_dictated"), ["insert", "dictated"]);
        assert_eq!(spoken("README.md"), ["readme", "md"]);
    }

    #[test]
    fn a_file_heard_wrong_is_the_projects_when_it_can_only_be_that() {
        let n = names();
        assert_eq!(n.file("composer.s"), Some("composer.rs"));
        assert_eq!(n.file("cargo.toml"), Some("Cargo.toml"));
        assert_eq!(n.file("agent.md"), Some("AGENTS.md"));
        assert_eq!(n.file("speech.swift"), Some("Speech.swift"));
        assert_eq!(n.file("composer.js"), None, "a file about to be made");
        assert_eq!(
            n.file("composers.rs"),
            None,
            "another one, about to be made"
        );
        assert_eq!(n.file("example.com"), None);
        let mut two = names();
        two.add(Kind::File, "composer.ts");
        assert_eq!(two.file("composer.s"), None, "it could be either");
    }

    #[test]
    fn a_name_needs_a_word_that_points_to_it() {
        let n = names();
        let f = n
            .beside("function", &words("does the insurer permission"), &[])
            .expect("the function");
        assert_eq!((f.shown, f.before, f.words), ("ensure_permission", true, 2));
        let f = n
            .beside("crate", &words("into the treadcore"), &[])
            .unwrap();
        assert_eq!((f.shown, f.words), ("trek-core", 1));
        assert!(n.beside("crate", &words("an empty"), &[]).is_none());
        assert!(
            n.beside("button", &words("ensure permission"), &[])
                .is_none()
        );
        assert!(
            n.beside("crate", &words("ensure permission"), &[])
                .is_none(),
            "a function isn't a crate"
        );
    }

    #[test]
    fn a_name_near_in_letters_only_is_not_the_one_said() {
        let mut n = names();
        for f in ["migration.rs", "logic.ts", "linux_input.rs"] {
            n.add(Kind::File, f);
        }
        for f in ["unmute_thread", "disconnect_peer", "set_value"] {
            n.add(Kind::Symbol, f);
        }
        let before = |cue: &str, said: &str| {
            n.beside(cue, &words(said), &[])
                .map(|f| f.shown.to_string())
        };
        for (cue, said) in [
            ("files", "all the composer"),
            ("file", "the composer"),
            ("files", "migration"),
            ("file", "the migration"),
            ("files", "the linux input"),
            ("function", "the mute thread"),
            ("function", "the connect peer"),
            ("function", "the get value"),
        ] {
            assert_eq!(before(cue, said), None, "{said} {cue}");
        }
        for (cue, said, name) in [
            ("file", "the linux input", "linux_input.rs"),
            ("file", "the cargo toml", "Cargo.toml"),
            ("function", "the unmute thread", "unmute_thread"),
            ("function", "the set values", "set_value"),
        ] {
            assert_eq!(before(cue, said).as_deref(), Some(name));
        }
        assert_eq!(n.file("login.ts"), None);
        assert_eq!(n.file("migretion.rs"), Some("migration.rs"));
        // Two it could be: neither.
        n.add(Kind::File, "linux_input.ts");
        n.add(Kind::Symbol, "sort_items_a");
        n.add(Kind::Symbol, "sort_items_b");
        assert!(n.beside("file", &words("the linux input"), &[]).is_none());
        assert!(
            n.beside("function", &words("the sort items"), &[])
                .is_none()
        );
    }

    #[test]
    fn a_thread_gives_the_names_it_mentions_latest_first() {
        assert_eq!(
            mentioned(
                "See `voice.rs` and crate::composer::begin_voice(); WorkspaceEvent is new. It works, e.g. here."
            ),
            ["WorkspaceEvent", "begin_voice", "voice.rs"]
        );
    }

    #[test]
    fn hints_are_the_names_a_recognizer_would_not_write() {
        let mut n = names();
        n.add(Kind::Branch, "main");
        let h = n.hints();
        assert!(h.contains(&"Cargo.toml".into()) && h.contains(&"Opus".into()));
        assert!(!h.contains(&"main".into()) && !h.contains(&"code-review".into()));
    }
}
