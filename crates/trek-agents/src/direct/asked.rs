//! The files a message asks for by name (`asked_files`), and whether they're there once the model
//! says it's done (`look`). Weak models do the work and then save it under another name, leave it
//! in a scratch folder, or describe the file instead of writing it; the session tells them once
//! (`note`).
//!
//! A wrong note costs more than a missed one: it sends the model off to make a file nobody
//! wanted. So only an instruction to the agent counts ("create notes.md", "save it as out.csv"),
//! read by the words right around the name. A file that's mentioned, read, removed, renamed, given
//! as an example, or written by the program the user wants isn't one, and neither is anything this
//! can't make sense of.

use super::executor::ToolExecutor;
use super::search;
use std::path::Path;
use std::time::{Duration, Instant};

/// A file the user asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    /// As the user named it, with `/` between its parts, relative to the session's folder.
    pub path: String,
    /// Asked for empty, or a file that usually is (`__init__.py`).
    pub may_be_empty: bool,
}

/// How an asked-for file stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    There,
    Missing,
    Empty,
    /// Not to be told without looking outside the session's folder, or for too long.
    Unsure,
}

/// A longer message is a document with a request in it somewhere, not a request.
const MAX_MESSAGE: usize = 30_000;
/// Most files one message is checked for.
const MAX_ASKED: usize = 12;

/// Messages that only pick up where the last one was cut off: what that one asked for still holds.
/// One that goes on to say something new is a request of its own.
pub fn picks_up(message: &str) -> bool {
    use trek_core::interrupted::note;
    let message = message.trim();
    let said = [note(true), note(false)]
        .iter()
        .find_map(|n| message.strip_suffix(n.trim()))
        .unwrap_or(message);
    let plain: String = said
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == ' ')
        .collect();
    matches!(
        plain.trim(),
        "continue"
            | "please continue"
            | "go on"
            | "carry on"
            | "keep going"
            | "resume"
            | "resume working"
            | "try again"
            | "retry"
            | "go ahead"
    )
}

/// Whether the model's last words already say the work isn't done, or ask the user something:
/// what to do next is the user's to say, and a missing file is no surprise.
pub fn holds_back(text: &str) -> bool {
    let text = text.replace('\u{2019}', "'").to_lowercase();
    let last = text.lines().rev().map(str::trim).find(|l| !l.is_empty());
    let last = last.unwrap_or_default().trim_end_matches(['*', '_', ')']);
    last.ends_with('?')
        || [
            "i can't",
            "i cannot",
            "i couldn't",
            "i could not",
            "i wasn't able",
            "i was not able",
            "i'm unable",
            "i am unable",
            "i'm not able",
            "i didn't create",
            "i did not create",
            "i didn't write",
            "i did not write",
            "i haven't created",
            "i have not created",
            "i haven't written",
            "i have not written",
            "i won't",
            "i will not",
            "before i create",
            "before i write",
        ]
        .iter()
        .any(|said| text.contains(said))
}

/// Whether a call hands work to another agent, which may still be making the files (or make them
/// in a worktree of its own).
pub fn hands_on(tool: &str, args: &str) -> bool {
    tool == "mcp_call"
        && serde_json::from_str::<serde_json::Value>(args).is_ok_and(|call| {
            matches!(
                call["tool"].as_str(),
                Some("delegate_task" | "start_thread" | "send_to_thread" | "handoff")
            )
        })
}

/// Whether a `bash` call leaves something running by the shell's own `&`, which may yet write the
/// files. `&&`, `2>&1` and `&>` aren't that; a quoted `&` may be taken for it, and costs a look.
pub fn leaves_running(args: &str) -> bool {
    let Ok(call) = serde_json::from_str::<serde_json::Value>(args) else {
        return false;
    };
    let command = call["command"].as_str().unwrap_or_default().as_bytes();
    (0..command.len()).any(|i| {
        command[i] == b'&'
            && !(i > 0 && matches!(command[i - 1], b'&' | b'>' | b'<' | b'|' | b'\\'))
            && !matches!(command.get(i + 1), Some(b'&' | b'>'))
    })
}

/// What the model is told, once, when files it was asked for aren't there: `missing` with how each
/// stands.
pub fn note(missing: &[(Asked, Standing)], cwd: &Path) -> String {
    let list: Vec<String> = missing
        .iter()
        .map(|(a, standing)| match standing {
            Standing::Empty => format!("- {} is there, but it's empty", a.path),
            _ => format!("- {} isn't there", a.path),
        })
        .collect();
    format!(
        "Before you finish, Trek checked {} for what the user asked for by name:\n{}\n\nIf you saved it under another name or somewhere else, put it at that exact path. If you only described it, write it now. If the request doesn't need it after all, change nothing and say why in a sentence.",
        cwd.display(),
        list.join("\n")
    )
}

/// The user's line about the same.
pub fn notice(missing: &[(Asked, Standing)]) -> String {
    let named = |empty: bool| {
        let names: Vec<&str> = missing
            .iter()
            .filter(|(_, s)| (*s == Standing::Empty) == empty)
            .map(|(a, _)| a.path.as_str())
            .collect();
        let (names, one) = match names.as_slice() {
            [] => return None,
            [one] => (one.to_string(), true),
            [rest @ .., last] => (format!("{} and {last}", rest.join(", ")), false),
        };
        Some(match (empty, one) {
            (false, true) => format!("{names} isn't there yet"),
            (false, false) => format!("{names} aren't there yet"),
            (true, true) => format!("{names} is empty"),
            (true, false) => format!("{names} are empty"),
        })
    };
    let stands: Vec<String> = [named(false), named(true)].into_iter().flatten().collect();
    format!(
        "The model said it was done, but {}, so it was asked to check {}.",
        stands.join(" and "),
        if missing.len() == 1 { "it" } else { "them" }
    )
}

// ---------------------------------------------------------------------------------------------
// Looking

/// How `asked` stands in `cwd`. Reads no file: sizes and names only.
pub async fn look(exec: &dyn ToolExecutor, cwd: &Path, asked: &Asked) -> Standing {
    if exec.is_local() {
        let (cwd, asked) = (cwd.to_path_buf(), asked.clone());
        return tokio::task::spawn_blocking(move || look_here(&cwd, &asked))
            .await
            .unwrap_or(Standing::Unsure);
    }
    // What can't go in `find`'s pattern as itself.
    if asked.path.contains(['*', '?', '[', '\\']) {
        return Standing::Unsure;
    }
    let path = search::quote(&format!("./{}", asked.path));
    let folder = search::quote(&match asked.path.rsplit_once('/') {
        Some((folder, _)) => format!("./{folder}"),
        None => ".".to_string(),
    });
    // The same places `same_place` takes, in `find`'s words.
    let (before, name) = match asked.path.rsplit_once('/') {
        Some((folder, name)) => (format!("{folder}/"), name),
        None => (String::new(), asked.path.as_str()),
    };
    let mut places = vec![format!("*/{before}{name}"), format!("*/{before}* {name}")];
    if !name.contains('.') {
        places.push(format!("*/{before}{name}.*"));
    }
    let places: Vec<String> = places
        .iter()
        .map(|p| format!("-ipath {}", search::quote(p)))
        .collect();
    let places = places.join(" -o ");
    // A link on the way may lead out of the folder: nothing past one is looked at, and `find`
    // follows none. A search that failed part way says nothing about what it didn't reach.
    let command = format!(
        "here=$(pwd -P) || exit 1
if there=$(cd {folder} 2>/dev/null && pwd -P); then
  case \"$there/\" in \"${{here%/}}/\"*) ;; *) echo unsure; exit 0;; esac
  if [ -h {path} ] || [ -d {path} ] || [ -s {path} ]; then echo there; exit 0; fi
  if [ -e {path} ]; then echo empty; exit 0; fi
elif [ -h {folder} ]; then echo unsure; exit 0; fi
skip='-name .git -prune -o -name node_modules -prune -o'
if [ -n \"$(find . $skip \\( {places} \\) \\( ! -type f -o -size +0 \\) -print 2>/dev/null)\" ]; then echo there
elif found=$(find . $skip \\( {places} \\) -print 2>/dev/null); then
  if [ -n \"$found\" ]; then echo empty; else echo missing; fi
else echo unsure; fi"
    );
    match exec.exec(&command, cwd, Some(LOOK_FOR)).await {
        Ok(ran) if ran.success() => match ran.stdout.trim() {
            "there" => Standing::There,
            "missing" => Standing::Missing,
            "empty" if asked.may_be_empty => Standing::There,
            "empty" => Standing::Empty,
            _ => Standing::Unsure,
        },
        _ => Standing::Unsure,
    }
}

/// How long one look may take, and how many files and folders it may pass.
const LOOK_FOR: Duration = Duration::from_secs(5);
const LOOK_AT: usize = 100_000;

fn look_here(cwd: &Path, asked: &Asked) -> Standing {
    let Ok(root) = cwd.canonicalize() else {
        return Standing::Unsure;
    };
    let path = root.join(&asked.path);
    // A folder on the way may be a link out of the session's folder: nothing past it is looked at.
    let parent = path
        .ancestors()
        .skip(1)
        .find_map(|p| p.canonicalize().ok())
        .unwrap_or_default();
    if !parent.starts_with(&root) {
        return Standing::Unsure;
    }
    match std::fs::symlink_metadata(&path) {
        Ok(m) if m.is_file() && m.len() == 0 && !asked.may_be_empty => return Standing::Empty,
        Ok(_) => return Standing::There,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Standing::Unsure,
    }
    // Not where its name says. "Create Button.tsx" may well mean among the other components, and
    // "src/api.ts" the one in a package: the same name further in will do.
    let home = trek_core::paths::home();
    let home = home.canonicalize().unwrap_or(home);
    if home.starts_with(&root) {
        // The whole home folder (or the disk) is no project, and walking it has macOS ask the user
        // about their Documents and Photos.
        return Standing::Unsure;
    }
    let wanted: Vec<String> = asked.path.split('/').map(str::to_lowercase).collect();
    let started = Instant::now();
    let walk = ignore::WalkBuilder::new(&root)
        .standard_filters(false)
        .follow_links(false)
        .filter_entry(|e| e.file_name() != ".git" && e.file_name() != "node_modules")
        .build();
    // What else a whole look can come to: the name found with nothing in it, or somewhere that
    // couldn't be looked in.
    let (mut empty, mut unread) = (false, false);
    for (seen, entry) in walk.enumerate() {
        if seen >= LOOK_AT || started.elapsed() > LOOK_FOR {
            return Standing::Unsure;
        }
        let Ok(entry) = entry else {
            unread = true;
            continue;
        };
        if same_place(entry.path(), &wanted) {
            match entry.metadata() {
                Ok(m) if m.is_file() && m.len() == 0 && !asked.may_be_empty => empty = true,
                _ => return Standing::There,
            }
        }
    }
    match (unread, empty) {
        (true, _) => Standing::Unsure,
        (false, true) => Standing::Empty,
        (false, false) => Standing::Missing,
    }
}

/// Whether `path` ends in `wanted` (lowercase parts), whatever the case: the file systems of most
/// people's computers don't tell `readme.md` from `README.md`. The file's own name may go on
/// before it ("my notes.txt" for `notes.txt`: the message may have had the space) and, for one
/// without an extension, after it (`Dockerfile.dev`).
fn same_place(path: &Path, wanted: &[String]) -> bool {
    let mut parts = path.components().rev();
    let mut wanted = wanted.iter().rev();
    let (Some(name), Some(want)) = (parts.next(), wanted.next()) else {
        return false;
    };
    let name = name.as_os_str().to_string_lossy().to_lowercase();
    let named = name == *want
        || name.ends_with(&format!(" {want}"))
        || (!want.contains('.') && name.starts_with(&format!("{want}.")));
    named
        && wanted.all(|w| {
            parts
                .next()
                .is_some_and(|p| p.as_os_str().to_string_lossy().to_lowercase() == *w)
        })
}

// ---------------------------------------------------------------------------------------------
// Reading the message

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    /// Lowercase.
    Word(String),
    File(String),
    /// Punctuation: `.` ends a sentence, as do `!`, `?` and `;`.
    Mark(char),
    /// Something quoted that isn't a file's name: never an instruction.
    Quoted,
}

impl Tok {
    fn word(&self) -> Option<&str> {
        match self {
            Tok::Word(w) => Some(w),
            _ => None,
        }
    }
    fn is(&self, w: &str) -> bool {
        self.word() == Some(w)
    }
    fn any(&self, words: &[&str]) -> bool {
        self.word().is_some_and(|w| words.contains(&w))
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum How {
    /// The file is what's made: "create notes.md".
    Itself,
    /// Something goes into it: "save the totals to out.csv". `bool`: a piece of writing does
    /// (a summary, notes), which no program the user asks for would write.
    Into(bool),
}

/// The files `message`, a user's message to a session in `cwd`, asks the agent to make.
pub fn asked_files(message: &str, cwd: &Path) -> Vec<Asked> {
    let text = request_of(message);
    if text.is_empty() || text.len() > MAX_MESSAGE {
        return vec![];
    }
    // The session's own folder spelled out is the same as leaving it off.
    let here = cwd.display().to_string().replace('\\', "/");
    let mut text = text.replace(['\u{2019}', '\u{2018}'], "'");
    for q in ['\u{201c}', '\u{201d}'] {
        text = text.replace(q, "\"");
    }
    if here.len() > 1 {
        text = without_folder(&text, &format!("{here}/"));
    }
    let text = without_quotes(&text);
    if on_hold(&text) || elsewhere(&text) {
        return vec![];
    }

    let mut sentences: Vec<Vec<Tok>> = Vec::new();
    let mut found: Vec<(String, How, usize)> = Vec::new();
    let mut program = false;
    // The list under a line ending in a colon is read as that line says.
    let mut list = List::None;
    let mut closed_section = false;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(heading) = line.strip_prefix('#') {
            let heading = tokens(heading.trim_start_matches('#'));
            closed_section = heading.iter().any(|t| t.any(CLOSED_SECTION));
            list = List::None;
            continue;
        }
        let (body, bullet) = without_bullet(line);
        // A checklist says what's done as well as what isn't.
        if body.starts_with("[ ]") || body.starts_with("[x]") || body.starts_with("[X]") {
            continue;
        }
        if !bullet {
            list = List::None;
        }
        let toks = tokens(body);
        if bullet && list == List::Files {
            let mut at = 0;
            while at < toks.len() && toks[at].any(ARTICLES) {
                at += 1;
            }
            if let Some(files) = named_from(&toks, at, false) {
                let n = sentences.len();
                found.extend(files.into_iter().map(|f| (f, How::Itself, n)));
            }
            sentences.push(toks);
            continue;
        }
        let readable = !closed_section && !(bullet && list == List::Closed);
        for sentence in split_sentences(&toks) {
            if readable {
                let asks = asks_in(sentence);
                program |= asks.program;
                let n = sentences.len();
                found.extend(asks.files.into_iter().map(|(f, how)| (f, how, n)));
            }
            sentences.push(sentence.to_vec());
        }
        if body.ends_with(':') {
            list = header(&toks);
        }
    }

    // Where one file goes in a folder explained elsewhere, the others may well go there too.
    if found.iter().any(|(f, _, _)| shorthand(f)) {
        return vec![];
    }
    // What a program the user asks for writes when it runs is there only once somebody runs it.
    program |= found.iter().any(|(f, _, _)| is_code(f));
    let runs = sentences
        .iter()
        .flatten()
        .any(|t| t.any(&["run", "execute", "running"]));
    let mut out: Vec<Asked> = Vec::new();
    for (path, how, n) in found {
        let programs_own = program && !runs && how == How::Into(false) && !is_code(&path);
        if programs_own
            || out
                .iter()
                .any(|a| a.path.to_lowercase() == path.to_lowercase())
            || sentences.iter().any(|s| taken_back(s, &path))
            || stands_for(&text, &path)
        {
            continue;
        }
        let name = path.rsplit('/').next().unwrap_or(&path);
        let may_be_empty = MAY_BE_EMPTY.contains(&name)
            || sentences[n]
                .iter()
                .any(|t| t.any(&["empty", "blank", "placeholder", "placeholders", "stub"]));
        out.push(Asked { path, may_be_empty });
    }
    // Too many to be sure of each: more likely a description of a project than a list of files.
    if out.len() > MAX_ASKED {
        return vec![];
    }
    out
}

/// Whether a path starts in a folder named all in capitals ("OUT/report.md"): as often a short name
/// for a folder elsewhere, explained somewhere the message doesn't repeat, as a real one.
fn shorthand(path: &str) -> bool {
    path.split_once('/').is_some_and(|(first, _)| {
        first.len() > 1
            && first
                .chars()
                .all(|c| c.is_ascii_uppercase() || "_-$".contains(c))
    })
}

/// `text` with `folder` (an absolute path, `/` at its end) left off the paths that start with it,
/// and not off one that has the same names further in ("archive/work/app/report.md").
fn without_folder(text: &str, folder: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(folder) {
        let (before, from) = rest.split_at(at);
        out.push_str(before);
        let starts = !out
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphanumeric() || "_-./~".contains(c));
        if !starts {
            out.push_str(folder);
        }
        rest = &from[folder.len()..];
    }
    out.push_str(rest);
    out
}

/// The part of a message that's a request in someone's own words: without the recap in front, and
/// from a sub-agent's or a hand-off's frame, what it frames. Nothing of Trek's own notes, of a
/// command, or of a message that sends the work to other models first.
fn request_of(message: &str) -> &str {
    let text = message.rsplit("</recap>").next().unwrap_or(message).trim();
    if trek_core::orchestrate::is_wake(text) || text.contains("<trek-consult") {
        return "";
    }
    if let Some(brief) = trek_core::lineage::handoff_brief(text) {
        return brief;
    }
    if let Some((_, task)) = text.split_once("\n\n<task>\n")
        && let Some(task) = task.strip_suffix("\n</task>")
    {
        return task;
    }
    if text.starts_with('/') {
        return "";
    }
    text
}

/// `text` without what's shown rather than said: code blocks, quoted lines, and what's between a
/// tag and its closing one (a paste, a page).
fn without_quotes(text: &str) -> String {
    let mut out = String::new();
    let mut fence: Option<&str> = None;
    let mut tag: Option<String> = None;
    for line in text.lines() {
        let bare = line.trim_start();
        if let Some(mark) = fence {
            if bare.starts_with(mark) {
                fence = None;
            }
            continue;
        }
        if let Some(close) = &tag {
            if line.contains(close.as_str()) {
                tag = None;
            }
            continue;
        }
        if let Some(mark) = ["```", "~~~"].into_iter().find(|m| bare.starts_with(m)) {
            fence = Some(mark);
            continue;
        }
        let indented = line.starts_with('\t') || line.starts_with("    ");
        if bare.starts_with('>') || (indented && !without_bullet(bare).1) {
            // The line still parts what's above from what's below.
            out.push('\n');
            continue;
        }
        if let Some(name) = bare
            .strip_prefix('<')
            .and_then(|r| r.split(['>', ' ']).next())
            .filter(|n| !n.is_empty() && n.chars().all(|c| c.is_alphanumeric() || "-_".contains(c)))
        {
            let close = format!("</{name}>");
            if text.contains(&close) {
                if !bare.contains(&close) {
                    tag = Some(close);
                }
                out.push('\n');
                continue;
            }
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// Whether the message asks for words rather than files, or for the work to wait.
fn on_hold(text: &str) -> bool {
    let text: String = text
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let text = text
        .replace("don't", "do not")
        .replace("dont ", "do not ")
        .replace("shouldn't", "should not");
    let words: Vec<&str> = text
        .split(' ')
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric() && c != '\''))
        .filter(|w| !w.is_empty())
        .collect();
    let spoken = format!(" {} ", words.join(" "));
    if [
        "plan first",
        "just a plan",
        "only a plan",
        "only plan",
        "plan only",
        "wait for my",
        "wait until i",
        "ask me first",
        "ask me before",
        "ask before",
        "show me first",
        "show me before",
        "dry run",
        "dry-run",
        "hypothetical",
        "in the chat",
        "in this chat",
        "in chat",
        "in your reply",
        "in your answer",
        "in your response",
        "in your next message",
        "not yet",
        "for now just",
        "do not actually",
        "do not save",
        "read-only",
        "read only",
        "switch back to",
        "then go back to main",
    ]
    .iter()
    .any(|p| spoken.contains(&format!(" {p} ")))
    {
        return true;
    }
    // "Don't create any files", but not "don't create any other files".
    let verbs = [
        "create", "write", "make", "change", "modify", "touch", "edit", "add", "save", "generate",
    ];
    for (at, _) in text
        .match_indices("do not ")
        .chain(text.match_indices("without "))
    {
        let rest: String = text[at..].chars().take(60).collect();
        let rest = rest.split(['.', ';', '!', '?', ',']).next().unwrap_or("");
        let mut words = rest
            .split(' ')
            .skip_while(|w| ["do", "not", "without"].contains(w));
        let verb = words.next().unwrap_or_default();
        let verb = verb.strip_suffix("ing").map_or(verb.to_string(), |stem| {
            verbs
                .iter()
                .find(|v| v.trim_end_matches('e') == stem)
                .map_or(stem.to_string(), |v| v.to_string())
        });
        if !verbs.contains(&verb.as_str()) {
            continue;
        }
        let rest: Vec<&str> = words.collect();
        let any_files = rest
            .iter()
            .any(|w| ["file", "files", "code", "anything"].contains(w));
        let besides = rest.iter().any(|w| {
            [
                "other",
                "else",
                "extra",
                "additional",
                "more",
                "existing",
                "new",
                "the",
                "these",
            ]
            .contains(w)
        });
        if (any_files && !besides) || rest.contains(&"yet") {
            return true;
        }
    }
    false
}

/// Whether the message sends the work somewhere else: another folder by its path, the user's
/// Desktop, a bucket. A bare name in it then says nothing about the session's folder.
fn elsewhere(text: &str) -> bool {
    text.split(|c: char| c.is_whitespace() || "`\"'()<>,".contains(c))
        .any(|w| {
            let low = w.to_lowercase();
            let low = low.trim_end_matches(['.', ':', ';', '!', '?']);
            let drive = low.as_bytes();
            let outside = [
                "~/",
                "../",
                "/users/",
                "/home/",
                "/tmp",
                "/var/",
                "/etc/",
                "/opt/",
                "/private/",
                "/volumes/",
                "/mnt/",
                "/srv/",
                "/usr/",
                "/root/",
                "$home",
                "s3://",
                "gs://",
                "ssh://",
                "~\\",
                "..\\",
                "%userprofile%",
            ]
            .iter()
            .any(|p| low.starts_with(p))
                || (drive.len() > 2
                    && drive[0].is_ascii_alphabetic()
                    && drive[1] == b':'
                    && (drive[2] == b'\\' || drive[2] == b'/'));
            // A folder is where to work; a file out there is only one to read.
            let file = low.rsplit(['/', '\\']).next().and_then(extension);
            (outside && file.is_none())
                || [
                    "desktop",
                    "downloads",
                    "icloud",
                    "dropbox",
                    "gist",
                    "s3",
                    "bucket",
                    "ssh",
                    "scp",
                    "worktree",
                    "worktrees",
                    "stash",
                ]
                .contains(&low)
        })
        || {
            let low = text.to_lowercase();
            [
                "home folder",
                "home directory",
                "documents folder",
                "google drive",
                "google doc",
                "another repo",
                "other repo",
                "another folder",
                "another project",
                "other project",
                "in the container",
                "inside the container",
                "on the server",
                "remote server",
                "in notion",
            ]
            .iter()
            .any(|p| low.contains(p))
        }
}

/// `line` without its bullet or number, and whether it had one.
fn without_bullet(line: &str) -> (&str, bool) {
    for b in ["- ", "* ", "+ ", "\u{2022} "] {
        if let Some(rest) = line.strip_prefix(b) {
            return (rest.trim_start(), true);
        }
    }
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    if (1..=2).contains(&digits) {
        for b in [". ", ") "] {
            if let Some(rest) = line[digits..].strip_prefix(b) {
                return (rest.trim_start(), true);
            }
        }
    }
    (line, false)
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum List {
    None,
    /// "Create these files:": each line is a file asked for.
    Files,
    /// "Please do the following:": each line is read as a sentence of the request.
    Open,
    /// "The script should:", "Example:": nothing in it is said to the agent.
    Closed,
}

fn header(toks: &[Tok]) -> List {
    let last = split_sentences(toks).last().copied().unwrap_or_default();
    let at = past_lead(last);
    let rest = &last[at..];
    if rest.first().is_some_and(|t| {
        t.any(&[
            "create", "write", "make", "generate", "produce", "add", "deliver", "draft",
        ])
    }) {
        // Up to "files", nothing but what kind and how many; after it, only where.
        let files = rest.iter().position(|t| t.is("files"));
        if let Some(n) = files
            && rest[1..n].iter().all(|t| {
                t.word()
                    .is_some_and(|w| !BLOCK.contains(&w) && !["test", "tests"].contains(&w))
            })
            && !rest[n..]
                .iter()
                .any(|t| t.any(&["for", "that", "which", "like", "if", "or"]))
        {
            return List::Files;
        }
    }
    let neutral = last.iter().all(|t| match t {
        Tok::Word(w) => NEUTRAL.contains(&w.as_str()),
        Tok::Mark(_) => true,
        _ => false,
    });
    if neutral { List::Open } else { List::Closed }
}

/// `line`'s words, names of files and punctuation.
fn tokens(line: &str) -> Vec<Tok> {
    let mut out = Vec::new();
    let mut rest = line.trim_start();
    while let Some(c) = rest.chars().next() {
        if c.is_whitespace() {
            rest = rest.trim_start();
            continue;
        }
        if matches!(c, '`' | '"' | '\'')
            && let Some(end) = rest[1..].find(c)
            && (c != '\'' || !rest[1 + end + 1..].starts_with(char::is_alphanumeric))
        {
            let inside = &rest[1..1 + end];
            out.push(match file_name(inside, true) {
                Some(f) => Tok::File(f),
                None => Tok::Quoted,
            });
            rest = &rest[1 + end + 1..];
            continue;
        }
        if "([{)]},:;!?\u{2014}\u{2013}\"`'*&".contains(c) {
            if c == '&' {
                out.push(Tok::Word("and".into()));
            } else if c != '*' {
                out.push(Tok::Mark(c));
            }
            rest = &rest[c.len_utf8()..];
            continue;
        }
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        let (mut word, after) = rest.split_at(end);
        rest = after;
        let mut marks = Vec::new();
        if !["e.g.", "i.e.", "etc.", "vs."].contains(&word.to_lowercase().as_str()) {
            while let Some(c) = word
                .chars()
                .next_back()
                .filter(|c| ".,:;!?)]}*\"'`\u{2014}".contains(*c))
            {
                // "fizz(n)" is one word.
                if c == ')' && word.contains('(') {
                    break;
                }
                if c != '*' {
                    marks.push(c);
                }
                word = &word[..word.len() - c.len_utf8()];
            }
        }
        if !word.is_empty() {
            let bare = word.strip_prefix('@').unwrap_or(word);
            out.push(match file_name(bare, false) {
                Some(f) => Tok::File(f),
                None if word.chars().all(|c| "-\u{2013}\u{2014}".contains(c)) => Tok::Mark('-'),
                None => Tok::Word(word.to_lowercase()),
            });
        }
        out.extend(marks.into_iter().rev().map(Tok::Mark));
    }
    out
}

fn split_sentences(toks: &[Tok]) -> Vec<&[Tok]> {
    let mut out = Vec::new();
    let mut from = 0;
    for (i, t) in toks.iter().enumerate() {
        if matches!(t, Tok::Mark('.' | '!' | '?' | ';')) {
            // The mark stays: a question isn't an instruction.
            out.push(&toks[from..=i]);
            from = i + 1;
        }
    }
    if from < toks.len() {
        out.push(&toks[from..]);
    }
    out
}

/// `s` as a file's name or relative path, when it's surely one: an extension files have (or a
/// name that needs none), and nothing that makes it a pattern, an address or a placeholder.
fn file_name(s: &str, quoted: bool) -> Option<String> {
    // Only Windows has `\\` between folders. Elsewhere it's part of a name nobody types on purpose.
    if cfg!(not(windows)) && s.contains('\\') {
        return None;
    }
    let s = s.trim().replace('\\', "/");
    let s = s.strip_prefix("./").unwrap_or(&s);
    if s.is_empty() || s.len() > 200 || s.starts_with(['/', '~', '-']) || s.contains("//") {
        return None;
    }
    if !s
        .chars()
        .all(|c| c.is_alphanumeric() || "_-./+@".contains(c) || (quoted && " ()',&".contains(c)))
    {
        return None;
    }
    let low = s.to_lowercase();
    if ["yyyy", "xxx", "nnn", "..", "mm-dd"]
        .iter()
        .any(|p| low.contains(p))
    {
        return None;
    }
    let parts: Vec<&str> = s.split('/').collect();
    let (name, folders) = parts.split_last()?;
    if folders
        .iter()
        .any(|f| f.trim().is_empty() || extension(f).is_some())
    {
        return None;
    }
    // A sentence in quotes may end in a file's name.
    if quoted && name.split(' ').count() > 4 {
        return None;
    }
    if BARE_NAMES.contains(name) {
        return Some(s.to_string());
    }
    extension(name)?;
    // "Next.js", "Node.js": what it's written with.
    if LIBRARIES.contains(&name.to_lowercase().as_str()) && folders.is_empty() {
        return None;
    }
    Some(s.to_string())
}

/// `name`'s extension, when it's one files have and there's a name before it.
fn extension(name: &str) -> Option<&str> {
    let (stem, ext) = name.rsplit_once('.')?;
    (stem.chars().any(char::is_alphanumeric)
        && EXTENSIONS.contains(&ext.to_lowercase().as_str())
        // "v1.c", "3.5.md": a name has a letter in it.
        && stem.chars().any(char::is_alphabetic))
    .then_some(ext)
}

fn is_code(path: &str) -> bool {
    extension(path).is_some_and(|e| CODE.contains(&e.to_lowercase().as_str()))
}

/// What one sentence asks for.
#[derive(Default)]
struct Asks {
    files: Vec<(String, How)>,
    /// It asks for a program, script or the like.
    program: bool,
}

/// Where the instruction in `toks` starts: past "please", "can you", "when you're done,".
fn past_lead(toks: &[Tok]) -> usize {
    let mut at = 0;
    // "When you're done, …", "After that, …"
    if toks
        .first()
        .is_some_and(|t| t.any(&["when", "once", "after"]))
        && let Some(comma) = toks.iter().take(9).position(|t| *t == Tok::Mark(','))
        && toks[..comma].iter().any(|t| {
            t.any(&[
                "done",
                "finished",
                "complete",
                "completed",
                "that",
                "this",
                "ready",
            ])
        })
    {
        at = comma + 1;
    }
    loop {
        let rest = &toks[at.min(toks.len())..];
        // A label: "Task: …", "Step 2: …", "Then, …"
        let label = rest
            .iter()
            .take(3)
            .position(|t| matches!(t, Tok::Mark(':' | ',' | '-' | ')')))
            .filter(|n| {
                *n > 0
                    && rest[..*n].iter().all(|t| {
                        t.word()
                            .is_some_and(|w| LABELS.contains(&w) || w.parse::<u32>().is_ok())
                    })
            });
        if let Some(n) = label {
            at += n + 1;
            continue;
        }
        let phrase = LEADS
            .iter()
            .find(|p| p.len() <= rest.len() && p.iter().zip(rest).all(|(word, tok)| tok.is(word)));
        if let Some(p) = phrase {
            at += p.len();
            continue;
        }
        // "I need a file called …", "we want …"; not "I write notes.md every day".
        if rest.len() > 1
            && rest[0].any(&["i", "we", "i'd", "we'd"])
            && rest[1].any(&["need", "want", "like"])
        {
            at += 1;
        }
        return at.min(toks.len());
    }
}

fn asks_in(sentence: &[Tok]) -> Asks {
    let mut out = Asks::default();
    let question = sentence.last() == Some(&Tok::Mark('?'));
    let starts = |words: &[&str]| sentence.len() > 1 && sentence[0].any(words);
    if question && !(starts(&["can", "could", "would", "will", "please"]) && sentence[1].is("you"))
    {
        return out;
    }
    let lower: Vec<&str> = sentence.iter().filter_map(Tok::word).collect();
    // Only perhaps, only later; made to be thrown away; or a line of a log.
    if lower.iter().any(|w| SILENT.contains(w))
        || lower.windows(2).any(|w| {
            matches!(
                w,
                ["failed", "to"] | ["no", "such"] | ["next", "time"] | ["a", "scratch"]
            ) || w[0] == "if" && PERHAPS.contains(&w[1])
        })
    {
        return out;
    }
    let at = past_lead(sentence);
    let mut starts_at = vec![at];
    // "Read the log and write what you find to notes.md": a later part counts when the sentence is
    // one instruction after another, and not about what some program should do.
    if sentence
        .get(at)
        .is_some_and(|t| t.any(CHAIN) || t.any(MAKE))
    {
        let verb = |t: &Tok| t.any(CHAIN) || t.any(MAKE);
        let mut i = at;
        while i + 1 < sentence.len() {
            i += 1;
            if sentence[i].any(&["that", "which"]) {
                // "…, which adds two numbers, then run it": on with the instruction.
                let then = sentence[i..]
                    .windows(3)
                    .position(|w| w[0] == Tok::Mark(',') && w[1].is("then") && verb(&w[2]));
                match then {
                    Some(n) if !sentence[i..i + n].iter().any(|t| t.any(MODAL)) => {
                        i += n + 1;
                        continue;
                    }
                    _ => break,
                }
            }
            if matches!(sentence[i], Tok::Mark(':' | '('))
                || sentence[i].any(DESCRIBES)
                || (sentence[i - 1].is("to") && verb(&sentence[i]))
            {
                break;
            }
            let joined =
                sentence[i - 1].any(&["and", "then", "also"]) || sentence[i - 1] == Tok::Mark(',');
            if joined && sentence[i].any(MAKE) {
                starts_at.push(i);
            }
        }
    }
    for (n, &at) in starts_at.iter().enumerate() {
        let end = starts_at.get(n + 1).copied().unwrap_or(sentence.len());
        let about_program = out.program;
        out.program |= asks_for_program(&sentence[at..end]);
        let Some((files, mut how)) = itself(sentence, at).or_else(|| into(sentence, at, end))
        else {
            // "make it read a.csv and write b.csv": the rest is what "it" does.
            if n == 0 && sentence.get(at).is_some_and(|t| t.is("make")) {
                break;
            }
            continue;
        };
        // "write a tool, read a.csv and write b.csv": perhaps what the tool does.
        if about_program && how == How::Itself {
            how = How::Into(false);
        }
        let named = sentence
            .iter()
            .position(|t| matches!(t, Tok::File(f) if *f == files[0]))
            .unwrap_or(0);
        if sentence[..named].iter().any(|t| t.any(SILENT_BEFORE)) {
            continue;
        }
        out.files.extend(files.into_iter().map(|f| (f, how)));
    }
    out
}

/// Whether the part of a sentence starting here asks for a program: "write a script that …".
fn asks_for_program(part: &[Tok]) -> bool {
    part.first()
        .is_some_and(|t| t.any(MAKE) || t.any(&["need", "want"]))
        && part[1..]
            .iter()
            .take_while(|t| !t.any(DESCRIBES) && !matches!(t, Tok::Mark(_)))
            .take(8)
            .any(|t| t.any(PROGRAMS))
}

/// "create notes.md", "write a new file called a.txt, b.txt and c.txt".
fn itself(s: &[Tok], at: usize) -> Option<(Vec<String>, How)> {
    let verb = s.get(at)?.word()?;
    if ![
        "create", "write", "make", "generate", "produce", "draft", "add",
    ]
    .contains(&verb)
    {
        return None;
    }
    let mut i = at + 1;
    let mut words = 0;
    loop {
        match s.get(i)? {
            Tok::File(_) => break,
            Tok::Word(w) => {
                words += 1;
                // "make the exporter read in.csv"
                let does = verb == "make" && (CHAIN.contains(&w.as_str()) || w == "write");
                if does
                    || words > 6
                    || BLOCK.contains(&w.as_str())
                    || w.starts_with(char::is_numeric)
                {
                    return None;
                }
            }
            // "a file, notes.md, with …"
            Tok::Mark(',' | ':') if s[i - 1].is("file") => {}
            _ => return None,
        }
        i += 1;
    }
    named_from(s, i, verb == "add").map(|files| (files, How::Itself))
}

/// "save the totals to out.csv", "write a function in sum.py", "call it notes.md": the part of a
/// sentence from `at` to `end`.
fn into(s: &[Tok], at: usize, end: usize) -> Option<(Vec<String>, How)> {
    let verb = s.get(at)?.word()?;
    if ["call", "name"].contains(&verb) {
        let mut i = at + 1;
        while s
            .get(i)?
            .any(&["it", "this", "that", "the", "file", "output", "new", "as"])
        {
            i += 1;
        }
        return (i > at + 1)
            .then(|| named_from(s, i, false))
            .flatten()
            .map(|f| (f, How::Into(false)));
    }
    if ["need", "want", "like"].contains(&verb) {
        // "I need a file called notes.md": past_lead took the "I".
        let named = s[at..].iter().position(|t| t.any(&["called", "named"]))? + at;
        let before = &s[at + 1..named];
        if before.len() > 6
            || before.iter().any(|t| t.any(BLOCK) || t.word().is_none())
            || !before.iter().any(|t| {
                t.any(&[
                    "file", "script", "document", "doc", "page", "report", "module", "note",
                ])
            })
        {
            return None;
        }
        return named_from(s, named + 1, false).map(|f| (f, How::Itself));
    }
    let preps: &[&str] = match verb {
        "write" | "save" | "export" | "output" | "put" | "store" | "dump" | "record" | "place"
        | "copy" | "convert" | "extract" => {
            &["to", "in", "into", "as", "at", "under", "called", "named"]
        }
        "generate" | "produce" | "draft" => &["to", "in", "into", "as", "at", "called", "named"],
        "create" | "make" | "build" | "implement" => &["in", "into", "as", "at", "called", "named"],
        "document" => &["in", "to", "into"],
        "summarize" | "summarise" => &["to", "into", "as"],
        "add" => &["as", "called", "named"],
        _ => return None,
    };
    let makes = [
        "write",
        "create",
        "make",
        "generate",
        "produce",
        "draft",
        "build",
        "implement",
    ]
    .contains(&verb);
    let mut i = at + 1;
    while i < end && i < at + 30 {
        let t = &s[i];
        // "write what was wrong to …" is still one thing to write.
        let asks = s
            .get(at + 1)
            .is_some_and(|t| t.any(&["what", "how", "why", "where", "which", "down"]));
        let describes = t.any(DESCRIBES) && !(asks && (i == at + 1 || t.any(STATES)));
        if describes || matches!(t, Tok::Mark(':' | '[' | '-')) {
            return None;
        }
        if *t == Tok::Mark('(') {
            i += s[i..].iter().position(|t| *t == Tok::Mark(')'))?;
            continue;
        }
        let Some(prep) = t.word().filter(|w| preps.contains(w)) else {
            i += 1;
            continue;
        };
        // "to parse", "to read": what it's for, not where it goes.
        if prep == "to" && s.get(i + 1).is_some_and(|n| n.any(CHAIN) || n.any(MAKE)) {
            return None;
        }
        // Up to the name, only words that lead to one: "to a new file called".
        let mut j = i + 1;
        while s.get(j).is_some_and(|t| t.any(TO_A_NAME)) {
            j += 1;
        }
        if !matches!(s.get(j), Some(Tok::File(_))) {
            i += 1;
            continue;
        }
        let what = &s[at + 1..i];
        let says = |words: &[&str]| what.iter().any(|t| t.any(words));
        let ends = |words: &[&str]| what.last().is_some_and(|t| t.any(words));
        let towards = ["to", "into"].contains(&prep);
        let file_before = what.iter().position(|t| matches!(t, Tok::File(_)));
        if
        // "write a script to out.csv" isn't a place for the script.
        (makes && towards && says(PROGRAMS))
            // "a link to docs.md", "changes to app.rs"
            || (prep == "to" && ends(POINTS_AT))
            // "make a fix in app.rs"
            || (verb == "make" && says(&["change", "changes", "edit", "edits", "fix", "fixes", "tweak", "update", "updates"]))
            // "a function like the one in old.js"
            || says(&["like", "one", "similar", "existing"])
            // "in the same folder as a.txt", "such as a.txt"
            || (prep == "as" && says(&["same", "such", "well", "long", "soon", "far", "known"]))
            // "notes on moving from a.yml to b.yml", "docs for converting a.csv to b.csv"
            || (makes && towards && file_before.is_some_and(|f| {
                f > 0 && (what[f - 1].is("from")
                    || what[f - 1].word().is_some_and(|w| w.ends_with("ing")))
            }))
        {
            return None;
        }
        return named_from(s, j, false).map(|f| (f, How::Into(says(WRITING))));
    }
    None
}

/// The file named at `s[i]` and any listed after it ("a.txt, b.txt and c.txt"), when what follows
/// leaves them the thing asked for: in "make a.py faster" or "add a.txt to the list" it doesn't.
fn named_from(s: &[Tok], mut i: usize, added: bool) -> Option<Vec<String>> {
    let mut files = Vec::new();
    loop {
        let Tok::File(f) = s.get(i)? else {
            return None;
        };
        files.push(f.clone());
        i += 1;
        while s
            .get(i)
            .is_some_and(|t| t.is("file") || *t == Tok::Mark(')'))
        {
            i += 1;
        }
        let mut next = i;
        while s
            .get(next)
            .is_some_and(|t| *t == Tok::Mark(',') || t.is("and") || t.any(ARTICLES))
        {
            next += 1;
        }
        if next > i && matches!(s.get(next), Some(Tok::File(_))) {
            i = next;
            continue;
        }
        // "a.txt, or b.txt": either will do.
        if s.get(next).is_some_and(|t| t.is("or")) {
            return None;
        }
        break;
    }
    let follows = match s.get(i) {
        None | Some(Tok::Mark(_) | Tok::Quoted) => true,
        Some(Tok::Word(w)) if w == "to" => !added,
        // "create report.md for each team": a pattern, not a name.
        Some(Tok::Word(w)) if w == "for" => {
            !s.get(i + 1).is_some_and(|t| t.any(&["each", "every"]))
        }
        Some(Tok::Word(w)) => FOLLOWS.contains(&w.as_str()),
        Some(Tok::File(_)) => false,
    };
    follows.then_some(files)
}

/// Whether `path` starts with a name the message gives to some folder ("OUT = …", then
/// "OUT/notes.md"), wherever that is.
fn stands_for(text: &str, path: &str) -> bool {
    let Some((name, _)) = path.split_once('/') else {
        return false;
    };
    text.match_indices(name).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + name.len()..].trim_start_matches(['`', '*', ' ']);
        !before.is_some_and(|c| c.is_alphanumeric() || c == '/')
            && (after.starts_with('=') || after.starts_with(": ") || after.starts_with("is "))
    })
}

/// Whether two paths are to files of one name.
fn same_name(a: &str, b: &str) -> bool {
    let name = |p: &str| p.rsplit('/').next().unwrap_or(p).to_lowercase();
    name(a) == name(b)
}

/// Whether `sentence` takes `path` back: it's to be removed, renamed or left alone.
fn taken_back(sentence: &[Tok], path: &str) -> bool {
    let named = sentence
        .iter()
        .position(|t| matches!(t, Tok::File(f) if same_name(f, path)));
    // The thing removed is right by the word: "delete it", "they should all be deleted".
    let removed = sentence.iter().enumerate().any(|(i, t)| {
        (t.any(REMOVES) || t.is("clean") && sentence.get(i + 1).is_some_and(|n| n.is("up")))
            && sentence[i.saturating_sub(6)..(i + 5).min(sentence.len())]
                .iter()
                .any(|t| t.any(POINTS_BACK) || matches!(t, Tok::File(f) if same_name(f, path)))
    });
    if removed {
        return true;
    }
    named.is_some_and(|at| {
        sentence[at.saturating_sub(6)..at].iter().any(|t| {
            t.any(&[
                "don't", "dont", "not", "never", "without", "avoid", "skip", "no", "ignore",
            ])
        }) || sentence[at.saturating_sub(3)..at]
            .windows(2)
            .any(|w| w[0].is("instead") && w[1].is("of"))
    })
}

const ARTICLES: &[&str] = &["a", "an", "the", "another", "one", "also", "new"];

/// What an instruction may open with.
const LEADS: &[&[&str]] = &[
    &["please"],
    &["can", "you"],
    &["could", "you"],
    &["would", "you"],
    &["will", "you"],
    &["i", "want", "you", "to"],
    &["i", "need", "you", "to"],
    &["i'd", "like", "you", "to"],
    &["i", "would", "like", "you", "to"],
    &["you", "should"],
    &["you", "must"],
    &["you", "need", "to"],
    &["your", "task", "is", "to"],
    &["your", "job", "is", "to"],
    &["the", "task", "is", "to"],
    &["make", "sure", "to"],
    &["be", "sure", "to"],
    &["remember", "to"],
    &["go", "ahead", "and"],
    &["let's"],
    &["now"],
    &["then"],
    &["next"],
    &["also"],
    &["and"],
    &["so"],
    &["ok"],
    &["okay"],
    &["first"],
    &["second"],
    &["third"],
    &["finally"],
    &["lastly"],
    &["afterwards"],
    &["just"],
    &["simply"],
    &["kindly"],
];

/// What may stand before a colon or a comma in front of one.
const LABELS: &[&str] = &[
    "task",
    "todo",
    "goal",
    "request",
    "step",
    "instructions",
    "now",
    "then",
    "next",
    "also",
    "finally",
    "first",
    "second",
    "third",
    "lastly",
    "ok",
    "okay",
    "hi",
    "hey",
    "hello",
    "trek",
    "thanks",
    "great",
    "yes",
    "sure",
    "afterwards",
    "deliverable",
    "please",
    "part",
];

/// The words a line above a list of instructions is made of.
const NEUTRAL: &[&str] = &[
    "please",
    "do",
    "the",
    "following",
    "steps",
    "step",
    "tasks",
    "task",
    "todo",
    "to-do",
    "things",
    "these",
    "this",
    "then",
    "now",
    "and",
    "in",
    "order",
    "next",
    "i",
    "need",
    "you",
    "to",
    "want",
    "your",
    "job",
    "is",
    "work",
    "instructions",
    "deliverables",
    "goals",
    "goal",
    "can",
    "could",
    "would",
    "first",
    "finally",
    "also",
    "three",
    "two",
    "four",
    "a",
    "few",
    "all",
    "of",
    "here",
    "are",
    "it",
    "for",
    "me",
    "each",
    "one",
    "by",
    "complete",
    "follow",
];

/// Verbs that make a file, or something in one.
const MAKE: &[&str] = &[
    "create",
    "write",
    "make",
    "generate",
    "produce",
    "draft",
    "add",
    "save",
    "export",
    "output",
    "put",
    "store",
    "dump",
    "record",
    "place",
    "copy",
    "convert",
    "extract",
    "build",
    "implement",
    "document",
    "summarize",
    "summarise",
    "call",
    "name",
    "need",
    "want",
    "like",
];

/// Verbs an instruction may start with before it gets to the file.
const CHAIN: &[&str] = &[
    "read",
    "analyze",
    "analyse",
    "look",
    "find",
    "fix",
    "run",
    "use",
    "take",
    "fetch",
    "count",
    "compute",
    "calculate",
    "parse",
    "sort",
    "summarize",
    "list",
    "compare",
    "check",
    "merge",
    "collect",
    "review",
    "go",
    "research",
    "update",
    "download",
    "combine",
    "clean",
    "filter",
    "group",
    "gather",
    "inspect",
    "investigate",
    "translate",
    "rewrite",
    "refactor",
    "test",
    "measure",
    "explore",
    "study",
    "scan",
    "search",
    "open",
    "pick",
    "choose",
    "design",
    "describe",
    "explain",
    "list",
    "load",
    "query",
    "split",
    "join",
    "transform",
    "turn",
    "work",
    "figure",
    "identify",
    "determine",
    "evaluate",
    "estimate",
    "add",
    "process",
    "print",
    "replace",
    "change",
    "remove",
    "validate",
    "verify",
    "handle",
    "install",
    "start",
    "do",
    "get",
    "show",
    "send",
    "keep",
    "track",
    "render",
    "serve",
    "log",
    "play",
    "draw",
    "plot",
    "reproduce",
    "audit",
];

/// Words after which a sentence is about something rather than an instruction.
const DESCRIBES: &[&str] = &[
    "that", "which", "who", "whose", "so", "should", "will", "would", "can", "could", "must",
    "might", "may", "when", "whenever", "if", "unless", "because", "while", "does", "is", "are",
    "was", "were", "has", "have", "did",
];

const MODAL: &[&str] = &[
    "should", "will", "would", "can", "could", "must", "might", "may",
];

const STATES: &[&str] = &[
    "is", "are", "was", "were", "has", "have", "does", "did", "changed",
];

/// Words that can't stand between a verb and the file it makes.
const BLOCK: &[&str] = &[
    "for", "to", "of", "in", "on", "from", "about", "with", "by", "like", "using", "into",
    "against", "per", "via", "than", "that", "which", "who", "what", "how", "why", "where", "when",
    "whether", "if", "sure", "and", "or", "not", "no", "as", "at", "mode", "it", "them", "is",
    "are", "every", "each", "all", "any", "your", "up", "out", "over", "support", "more", "copy",
    "backup", "see", "similar", "same", "under", "between", "through", "without", "because", "so",
    "use", "changes", "edits", "missing", "existing", "both",
];

/// Words that lead from "to" or "in" to a file's name.
const TO_A_NAME: &[&str] = &[
    "a", "an", "the", "new", "file", "called", "named", "single", "one", "separate", "markdown",
    "text", "csv", "json", "html", "python", "output", "your", "my",
];

/// What may come after the name with the file still the thing asked for.
const FOLLOWS: &[&str] = &[
    "with",
    "containing",
    "that",
    "which",
    "where",
    "for",
    "from",
    "in",
    "inside",
    "under",
    "at",
    "using",
    "based",
    "so",
    "showing",
    "listing",
    "describing",
    "explaining",
    "summarizing",
    "summarising",
    "covering",
    "comparing",
    "holding",
    "and",
    "then",
    "as",
    "via",
    "by",
    "on",
    "including",
    "please",
    "too",
    "also",
    "now",
    "next",
    "first",
    "beside",
    "alongside",
    "once",
    "after",
    "before",
    "saying",
    "reading",
    "exactly",
    "only",
    "documenting",
    "implementing",
    "defining",
    "exporting",
    "having",
    "whose",
    "it",
    "there",
    "instead",
    "when",
];

/// Programs, and parts of one: what they write, they write when they run.
const PROGRAMS: &[&str] = &[
    "script",
    "program",
    "function",
    "tool",
    "cli",
    "app",
    "application",
    "class",
    "module",
    "command",
    "service",
    "bot",
    "workflow",
    "macro",
    "method",
    "endpoint",
    "server",
    "pipeline",
    "job",
    "parser",
    "converter",
    "exporter",
    "generator",
    "scraper",
    "crawler",
    "library",
    "package",
    "plugin",
    "extension",
    "handler",
    "wrapper",
    "utility",
    "daemon",
    "hook",
    "action",
    "api",
    "code",
    "feature",
    "option",
    "flag",
    "button",
    "logger",
    "helper",
    "routine",
    "query",
];

/// Writing an agent does itself.
const WRITING: &[&str] = &[
    "summary",
    "notes",
    "note",
    "report",
    "explanation",
    "documentation",
    "docs",
    "design",
    "findings",
    "answer",
    "answers",
    "review",
    "analysis",
    "conclusion",
    "conclusions",
    "essay",
    "poem",
    "story",
    "letter",
    "plan",
    "changelog",
    "guide",
    "overview",
    "description",
    "spec",
    "reasoning",
    "recommendation",
    "recommendations",
    "reply",
    "draft",
    "article",
    "post",
];

/// "a link to docs.md": the file after it is what's pointed at.
const POINTS_AT: &[&str] = &[
    "link",
    "links",
    "reference",
    "references",
    "path",
    "paths",
    "pointer",
    "redirect",
    "change",
    "changes",
    "edit",
    "edits",
    "update",
    "updates",
    "fix",
    "fixes",
    "similar",
    "equivalent",
    "identical",
    "comparable",
    "attention",
    "addition",
    "additions",
    "improvements",
    "according",
    "related",
    "due",
    "close",
    "next",
    "prior",
    "symlink",
    "alternative",
    "introduction",
    "migration",
    "conversion",
    "response",
    "way",
];

const REMOVES: &[&str] = &[
    "delete",
    "remove",
    "rm",
    "unlink",
    "rename",
    "renamed",
    "renaming",
    "move",
    "moved",
    "moving",
    "mv",
    "discard",
    "cleanup",
    "undo",
    "revert",
    "erase",
    "trash",
    "deleted",
    "removed",
    "deleting",
    "removing",
    "drop",
    "git-ignore",
    "archive",
];

const POINTS_BACK: &[&str] = &[
    "it",
    "them",
    "that",
    "this",
    "these",
    "those",
    "everything",
    "both",
    "file",
    "files",
    "again",
    "afterwards",
];

/// Words that make a whole sentence unsure: something for later or for the moment, or the words
/// of an error.
const SILENT: &[&str] = &[
    "optionally",
    "perhaps",
    "maybe",
    "later",
    "eventually",
    "someday",
    "tomorrow",
    "temporary",
    "temp",
    "throwaway",
    "intermediate",
    "denied",
    "traceback",
    "imagine",
    "suppose",
    "pretend",
];

/// "create notes.md if needed"
const PERHAPS: &[&str] = &[
    "needed",
    "necessary",
    "possible",
    "you",
    "there",
    "there's",
    "it",
    "applicable",
    "appropriate",
    "that",
    "so",
    "anything",
    "not",
    "required",
    "wanted",
    "useful",
    "they",
];

/// Words that do before the file's name: a condition, an example.
const SILENT_BEFORE: &[&str] = &[
    "if",
    "unless",
    "whether",
    "otherwise",
    "optional",
    "might",
    "e.g.",
    "i.e.",
    "example",
    "examples",
    "instance",
    "similar",
    "either",
];

/// Headings whose section isn't said to the agent.
const CLOSED_SECTION: &[&str] = &[
    "example",
    "examples",
    "background",
    "context",
    "current",
    "behaviour",
    "behavior",
    "usage",
    "notes",
    "later",
    "future",
    "non-goals",
    "spec",
    "specification",
    "reference",
    "log",
    "logs",
    "output",
    "expected",
    "actual",
    "reproduce",
    "history",
    "features",
    "how",
    "why",
    "not",
];

const MAY_BE_EMPTY: &[&str] = &["__init__.py", ".gitkeep", ".keep", ".nojekyll", "py.typed"];

/// Files that go without an extension. Not README or LICENSE: "write a README" means README.md
/// as often as not.
const BARE_NAMES: &[&str] = &[
    "Dockerfile",
    "Makefile",
    "Containerfile",
    "Procfile",
    "Justfile",
    "Gemfile",
    "Rakefile",
    "Vagrantfile",
    "Brewfile",
    "Jenkinsfile",
    ".gitignore",
    ".dockerignore",
    ".editorconfig",
    ".gitattributes",
    ".nojekyll",
    ".gitkeep",
];

/// Names of libraries that look like files.
const LIBRARIES: &[&str] = &[
    "node.js",
    "next.js",
    "vue.js",
    "three.js",
    "d3.js",
    "express.js",
    "react.js",
    "nuxt.js",
    "chart.js",
    "ember.js",
    "backbone.js",
    "angular.js",
    "alpine.js",
    "p5.js",
    "discord.js",
    "moment.js",
    "day.js",
    "nest.js",
    "solid.js",
    "anime.js",
    "matter.js",
    "babylon.js",
    "socket.js",
    "bun.sh",
];

/// Extensions of programs' own source.
const CODE: &[&str] = &[
    "py", "js", "mjs", "cjs", "jsx", "ts", "tsx", "mts", "cts", "rb", "php", "java", "kt", "kts",
    "swift", "c", "cc", "cpp", "cxx", "h", "hh", "hpp", "cs", "go", "rs", "zig", "lua", "r", "jl",
    "pl", "sh", "bash", "zsh", "fish", "ps1", "bat", "cmd", "dart", "ex", "exs", "erl", "hs", "ml",
    "scala", "clj", "elm", "asm", "vue", "svelte", "sql", "html", "htm", "css",
];

const EXTENSIONS: &[&str] = &[
    "txt",
    "md",
    "markdown",
    "mdx",
    "rst",
    "adoc",
    "org",
    "tex",
    "bib",
    "html",
    "htm",
    "css",
    "scss",
    "sass",
    "less",
    "js",
    "mjs",
    "cjs",
    "jsx",
    "ts",
    "tsx",
    "mts",
    "cts",
    "vue",
    "svelte",
    "astro",
    "json",
    "jsonc",
    "json5",
    "jsonl",
    "ndjson",
    "yaml",
    "yml",
    "toml",
    "ini",
    "cfg",
    "conf",
    "properties",
    "xml",
    "svg",
    "csv",
    "tsv",
    "sql",
    "sqlite",
    "db",
    "py",
    "pyi",
    "ipynb",
    "typed",
    "rb",
    "php",
    "java",
    "kt",
    "kts",
    "swift",
    "c",
    "h",
    "cc",
    "cpp",
    "cxx",
    "hpp",
    "hh",
    "cs",
    "go",
    "rs",
    "zig",
    "lua",
    "r",
    "jl",
    "pl",
    "sh",
    "bash",
    "zsh",
    "fish",
    "ps1",
    "bat",
    "cmd",
    "patch",
    "diff",
    "log",
    "pdf",
    "docx",
    "xlsx",
    "pptx",
    "doc",
    "xls",
    "ppt",
    "odt",
    "rtf",
    "epub",
    "png",
    "jpg",
    "jpeg",
    "gif",
    "webp",
    "ico",
    "icns",
    "bmp",
    "tiff",
    "mp3",
    "wav",
    "mp4",
    "mov",
    "webm",
    "zip",
    "tar",
    "gz",
    "tgz",
    "dot",
    "gv",
    "mmd",
    "puml",
    "proto",
    "graphql",
    "gql",
    "tf",
    "hcl",
    "nix",
    "cmake",
    "gradle",
    "dart",
    "ex",
    "exs",
    "erl",
    "hs",
    "ml",
    "scala",
    "clj",
    "elm",
    "asm",
    "wasm",
    "wat",
    "glsl",
    "wgsl",
    "plist",
    "ics",
    "eml",
    "vcf",
    "parquet",
    "npy",
    "pkl",
    "onnx",
    "dat",
    "bin",
    "keep",
    "lock",
];

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(message: &str) -> Vec<String> {
        asked_files(message, Path::new("/work/app"))
            .into_iter()
            .map(|a| a.path)
            .collect()
    }

    #[test]
    fn files_asked_for_by_name_are_found() {
        for (message, files) in [
            ("Create hello.txt", &["hello.txt"][..]),
            ("Create a.txt, and b.txt.", &["a.txt", "b.txt"]),
            // The session's folder is /work/app: left off a path in it, not out of another.
            ("Create /work/app/report.md", &["report.md"]),
            (
                "Create archive/work/app/report.md",
                &["archive/work/app/report.md"],
            ),
            (
                "create a file called hello.txt with the text hi",
                &["hello.txt"],
            ),
            (
                "Please write a haiku about rain and save it as `poem.txt`.",
                &["poem.txt"],
            ),
            (
                "Can you make a new file named docs/intro.md?",
                &["docs/intro.md"],
            ),
            (
                "Write a short summary of notes.txt to summary.md",
                &["summary.md"],
            ),
            (
                "Read sales.csv, work out the total per region and write it to out/totals.json.",
                &["out/totals.json"],
            ),
            (
                "Create index.html, style.css and app.js for a small to-do list.",
                &["index.html", "style.css", "app.js"],
            ),
            (
                "Write a function fizz(n) in fizz.py that returns True if n is divisible by 3",
                &["fizz.py"],
            ),
            (
                "Build a snake game in snake.html with arrow keys or WASD",
                &["snake.html"],
            ),
            (
                "Fix the bug in parser.py and write what was wrong to FIX.md",
                &["FIX.md"],
            ),
            (
                "Read ~/logs/app.log and write what you find to findings.md",
                &["findings.md"],
            ),
            ("Convert data.csv to data.json", &["data.json"]),
            (
                "I need a file called notes.md with three bullet points.",
                &["notes.md"],
            ),
            (
                "Task: create config.toml with a [server] section",
                &["config.toml"],
            ),
            (
                "When you're done, write a summary to SUMMARY.md.",
                &["SUMMARY.md"],
            ),
            (
                "Create these files:\n- a.txt: one\n- b.txt: two",
                &["a.txt", "b.txt"],
            ),
            (
                "Please do the following:\n1. Read in.csv\n2. Write the rows over 10 to big.csv",
                &["big.csv"],
            ),
            (
                "Write sum.py, which adds two numbers, then run it and save the output to result.txt",
                &["sum.py", "result.txt"],
            ),
            (
                "Create the report.md file. Don't change any other files.",
                &["report.md"],
            ),
            (
                "Create /work/app/src/new.rs with an empty main",
                &["src/new.rs"],
            ),
            ("Write a script that renames photos in rename.py", &[]),
            (
                "Write a script in rename_photos.py that sorts photos by date",
                &["rename_photos.py"],
            ),
            (
                "Look at the code and write a Dockerfile for it",
                &["Dockerfile"],
            ),
            ("Create a Dockerfile for this app", &["Dockerfile"]),
            ("Summarise the meeting into minutes.md", &["minutes.md"]),
            (
                "Write an explanation of how the cache works in docs/CACHE.md",
                &["docs/CACHE.md"],
            ),
            (
                "Create hello.txt. Don't create any other files.",
                &["hello.txt"],
            ),
            ("Write the answer to \"my answer.txt\"", &["my answer.txt"]),
            (
                "Generate a CHANGELOG.md from the git log",
                &["CHANGELOG.md"],
            ),
        ] {
            assert_eq!(asked(message), files, "{message}");
        }
    }

    /// Each of these names a file nobody is asking this agent to make, or leaves it unsure.
    #[test]
    fn anything_less_than_a_plain_request_is_left_alone() {
        for message in [
            // Either will do.
            "Create a.txt, or b.txt.",
            "Create a.txt or b.txt",
            // A folder that may be a short name for one elsewhere.
            "Write your findings to AUD/areas/pages.md",
            "Write `AUD/areas/pages.md` and `pages.findings.json` after every finding",
            "Create OUT/report.md with the results",
            // Mentioned or read.
            "What does config.toml do?",
            "Read notes.txt and tell me what it says",
            "Fix the failing test in parser_test.py",
            "Why is main.rs so slow?",
            "Explain app.js to me",
            "Look at package.json and update the version",
            "Use the colours from theme.css",
            "I created hello.txt yesterday, is it any good?",
            "The build writes bundle.js to dist, why?",
            "Who wrote README.md?",
            "I write notes.md every day by hand",
            "Open index.html in the browser",
            "Run script.py",
            "Compare a.txt with b.txt",
            "List the functions in utils.py",
            "Add tests for parser.py",
            "Add a link to docs.md",
            "Add foo.txt to the ignore list",
            "Write tests for lexer.rs",
            "Write documentation for api.ts",
            "Add logging to server.py",
            "Make main.py faster",
            "Make main.py and util.py consistent",
            "Make run.sh executable",
            "Make a change to config.yaml",
            "Make a small fix in app.rs",
            "Create a function like the one in old.js",
            "Create a pull request for main.rs",
            "Create a copy of data.csv",
            "Write package.json scripts for linting",
            "Make sure report.md exists",
            "Save the file in the same folder as data.csv",
            // Removed, renamed, taken back.
            "Delete temp.txt",
            "Rename old.txt to new.txt",
            "Move a.txt into docs/a.txt",
            "Create test.txt, read it back, then delete it",
            "Create out.csv to check the export works. Remove it afterwards.",
            "Write the plan to plan.md and then rename it",
            "Create a temporary file scratch.txt to test writing",
            "Don't create notes.md",
            "Please do not write summary.md, just fix the bug",
            "Fix it without creating helper.py",
            "Instead of creating util.js, put the code where it's used",
            // Examples, conditions, choices.
            "Name the files by date, like 2026-01-01.md",
            "For example, create hello.txt",
            "If the tests fail, create errors.md",
            "Create errors.md if needed",
            "Create a.txt or b.txt, whichever you like",
            "Maybe write a notes.md",
            "Unless it's there already, create config.json",
            "Create report-YYYY-MM-DD.md",
            "Create <name>.md for each team",
            "Create summary.md for each folder",
            "Add *.log to the list",
            "Later we'll create docs.md",
            // Questions.
            "How do I create a config.toml?",
            "Should I create index.ts?",
            "Did you create out.csv?",
            "What would happen if you write to data.json?",
            "Could you tell me how to create main.go?",
            "Can you explain why it creates cache.db?",
            // What a program should do.
            "Write a script that creates output.csv",
            "Write a Python script to read in.csv and write out.csv",
            "Add a command that saves the state to state.json",
            "Add an option to write logs to trek.log",
            "Make it save to settings.json",
            "Make the exporter read in.csv and write out.csv",
            "The script should read in.csv. It should write out.csv.",
            "Write a program. It reads numbers. Save the results to results.txt",
            "Write docs for converting a.yml to b.yml",
            "Build a CLI with these features:\n- read in.csv\n- write out.csv",
            "The exporter does this:\n1. Create index.html\n2. Write app.css",
            "Write a script to clean up data.json",
            // Words, not files; or not yet.
            "Plan first: create api.ts with the routes",
            "Don't write any files. Create a design for store.ts",
            "Show me first, then create main.css",
            "Draft config.yaml here in chat",
            "Don't create index.html yet, tell me how you would",
            "Wait for my go-ahead, then create deploy.sh",
            // Shown, not said.
            "This fails:\n```\ncreate hello.txt\n```",
            "> create hello.txt\n\nWhat does this mean?",
            "The log says\n    write out.txt failed",
            "Commit it with the message \"Add hello.txt\"",
            "The ticket says: create hello.txt",
            "create mode 100644 hello.txt",
            "write hello.txt: permission denied",
            "## Example\nCreate hello.txt",
            "<issue>\nCreate hello.txt\n</issue>\nIs this worth doing?",
            "- [x] Create hello.txt\n- [ ] Create other.txt",
            // Somewhere else.
            "Create notes.txt on my Desktop",
            "Create notes.txt in ~/Documents",
            "In /tmp/x, create notes.txt",
            "Create ../other/notes.txt",
            "Write /etc/app/config.toml",
            "Create ~/notes.txt",
            "OUT = `~/runs/today/log.txt`'s folder. Create OUT/notes.txt",
            "Copy notes.txt to ~/backup/notes.txt",
            "Create a worktree and add notes.txt there",
            "Create notes.txt in another repo",
            // Not files.
            "Create a Next.js app",
            "Write a server in Node.js",
            "Create a site like example.com",
            "Create version 1.2.3",
            "Write a README",
            "See https://example.com/create/hello.txt",
            "Create a class User.Profile",
            "/create hello.txt",
            "go",
            "",
        ] {
            assert_eq!(asked(message), Vec::<String>::new(), "{message}");
        }
    }

    /// Whatever is typed, reading it never fails: every run of words from the real ones, cut off
    /// anywhere.
    #[test]
    fn no_message_trips_the_reader() {
        let words = [
            "create",
            "write",
            "save",
            "call",
            "name",
            "need",
            "make",
            "add",
            "it",
            "to",
            "in",
            "as",
            "a",
            "the",
            "file",
            "called",
            "and",
            "then",
            "that",
            "what",
            "when",
            "done",
            "a.txt",
            "b.py",
            "`c d.md`",
            "\"",
            "'",
            "`",
            "(",
            ")",
            ":",
            ",",
            ".",
            "?",
            "-",
            "delete",
            "instead",
            "of",
            "I",
            "can",
            "you",
            "for",
            "each",
            "\u{2019}",
            "\u{e9}t\u{e9}.md",
            "1.",
            "#",
            ">",
            "<b>",
            "</b>",
            "```",
            "\n",
        ];
        // A fixed sequence (an LCG), so a failure can be had again.
        let mut n = 7u64;
        for _ in 0..20_000 {
            let mut message = String::new();
            for _ in 0..(n >> 33) % 9 {
                n = n.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                message.push_str(words[((n >> 33) % words.len() as u64) as usize]);
                if n >> 40 & 3 != 0 {
                    message.push(' ');
                }
            }
            n = n.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            asked(&message);
            holds_back(&message);
            picks_up(&message);
        }
    }

    #[test]
    fn only_the_request_itself_is_read() {
        // A sub-agent's task, out of its frame.
        let task = trek_core::orchestrate::child_prompt(
            trek_core::orchestrate::Mode::Implement,
            "Write the findings to findings.md",
        );
        assert_eq!(asked(&task), ["findings.md"]);
        // The recap before a message says what was asked earlier.
        assert_eq!(
            asked("<recap>\nUser: create old.txt\n</recap>\n\nCreate new.txt"),
            ["new.txt"]
        );
        let brief = trek_core::lineage::handoff_prompt("Create next.md", None);
        assert_eq!(asked(&brief), ["next.md"]);
        // Trek's own words, and a message that asks other models first.
        assert!(asked("[Trek] Sub-agent done. Create x.txt").is_empty());
        assert!(
            asked("Create x.txt\n\n<trek-consult style=\"advise\">\n</trek-consult>").is_empty()
        );
        // Too long to be a request, and too many names to be one.
        assert!(asked(&format!("Create x.txt. {}", "word ".repeat(7_000))).is_empty());
        let many: Vec<String> = (0..20).map(|i| format!("f{i}.txt")).collect();
        assert!(asked(&format!("Create {}", many.join(", "))).is_empty());
    }

    #[test]
    fn files_that_may_be_empty_are_known() {
        let of = |m: &str| asked_files(m, Path::new("/work/app"))[0].may_be_empty;
        assert!(of("Create an empty file called marker.txt"));
        assert!(of("Create pkg/__init__.py"));
        assert!(!of("Create notes.txt"));
    }

    #[test]
    fn a_question_or_a_failure_owned_up_to_holds_the_check_back() {
        assert!(holds_back("Which format would you like?"));
        assert!(holds_back("I couldn't write the file: the disk is full."));
        assert!(holds_back("I can\u{2019}t do that here."));
        assert!(!holds_back("Done. I've created the file."));
        assert!(!holds_back("Is it done? Yes.\nAll set."));
        assert!(!holds_back(""));
        assert!(picks_up("Continue"));
        for waiting in [true, false] {
            assert!(picks_up(&trek_core::interrupted::prompt(
                "Resume working",
                waiting
            )));
            assert!(!picks_up(&trek_core::interrupted::prompt(
                "Create new.md",
                waiting
            )));
        }
        assert!(!picks_up("Continue with the docs"));
        assert!(!picks_up("Continue\nCreate new.md instead."));
    }

    fn folder(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("trek_asked_{name}_{}", super::super::next_id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn file(path: &str) -> Asked {
        Asked {
            path: path.into(),
            may_be_empty: false,
        }
    }

    #[test]
    fn a_file_is_looked_for_under_its_name_in_the_folder() {
        let dir = folder("look");
        let write = |p: &str, text: &str| {
            let p = dir.join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        };
        write("there.txt", "x");
        write("empty.txt", "");
        write("web/src/Button.tsx", "x");
        write("Notes.MD", "x");
        write("my list.txt", "x");
        write("report_final.md", "x");
        write("Dockerfile.dev", "x");
        std::fs::create_dir_all(dir.join("folder.d.md")).unwrap();
        let at = |p: &str| look_here(&dir, &file(p));
        assert_eq!(at("there.txt"), Standing::There);
        write("docs/blank.md", "");
        assert_eq!(at("blank.md"), Standing::Empty);
        write("more/blank.md", "x");
        assert_eq!(at("blank.md"), Standing::There);
        assert_eq!(at("empty.txt"), Standing::Empty);
        assert_eq!(
            look_here(
                &dir,
                &Asked {
                    path: "empty.txt".into(),
                    may_be_empty: true
                }
            ),
            Standing::There
        );
        // Further in, under the same name and folders.
        assert_eq!(at("Button.tsx"), Standing::There);
        assert_eq!(at("src/Button.tsx"), Standing::There);
        assert_eq!(at("lib/Button.tsx"), Standing::Missing);
        assert_eq!(at("notes.md"), Standing::There);
        assert_eq!(at("list.txt"), Standing::There);
        assert_eq!(at("Dockerfile"), Standing::There);
        assert_eq!(at("folder.d.md"), Standing::There);
        assert_eq!(at("report.md"), Standing::Missing);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(at("there.txt"), Standing::Unsure, "no folder to look in");
    }

    /// Nothing outside the session's folder is looked at, by a link or otherwise, nor a home
    /// folder walked.
    #[cfg(unix)]
    #[test]
    fn it_never_looks_outside_the_folder() {
        let (dir, outside) = (folder("in"), folder("out"));
        std::fs::write(outside.join("secret.txt"), "x").unwrap();
        std::os::unix::fs::symlink(&outside, dir.join("linked")).unwrap();
        assert_eq!(
            look_here(&dir, &file("linked/secret.txt")),
            Standing::Unsure
        );
        assert_eq!(look_here(&dir, &file("linked/none.txt")), Standing::Unsure);
        assert_eq!(look_here(&dir, &file("secret.txt")), Standing::Missing);
        assert_eq!(
            look_here(Path::new("/"), &file("no-such-file-anywhere.txt")),
            Standing::Unsure
        );
        std::fs::remove_dir_all(&dir).unwrap();
        std::fs::remove_dir_all(&outside).unwrap();
    }

    /// What couldn't be looked in may be where it is.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_folder_that_cant_be_read_leaves_it_open() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = folder("shut");
        let shut = dir.join("shut");
        std::fs::create_dir_all(&shut).unwrap();
        std::fs::write(dir.join("here.txt"), "x").unwrap();
        std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o000)).unwrap();
        // An administrator reads it all the same.
        if std::fs::read_dir(&shut).is_err() {
            assert_eq!(look_here(&dir, &file("none.txt")), Standing::Unsure);
            assert_eq!(look_here(&dir, &file("here.txt")), Standing::There);
        }
        std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// In a sandbox the same is asked through its shell.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_sandbox_is_asked_through_its_shell() {
        struct Remote(super::super::LocalExecutor);
        impl ToolExecutor for Remote {
            fn exec<'a>(
                &'a self,
                command: &'a str,
                cwd: &'a Path,
                timeout: Option<Duration>,
            ) -> futures::future::BoxFuture<'a, anyhow::Result<super::super::executor::ExecOutput>>
            {
                self.0.exec(command, cwd, timeout)
            }
            fn read<'a>(
                &'a self,
                _: &'a Path,
            ) -> futures::future::BoxFuture<'a, anyhow::Result<Option<Vec<u8>>>> {
                unreachable!("no file is read")
            }
            fn write<'a>(
                &'a self,
                _: &'a Path,
                _: &'a [u8],
            ) -> futures::future::BoxFuture<'a, anyhow::Result<()>> {
                unreachable!("no file is written")
            }
        }
        let dir = folder("remote");
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("it's.txt"), "x").unwrap();
        std::fs::write(dir.join("empty.txt"), "").unwrap();
        std::fs::write(dir.join("sub/deep.txt"), "x").unwrap();
        std::fs::write(dir.join("sub/blank.txt"), "").unwrap();
        std::fs::write(dir.join("sub/my list.txt"), "x").unwrap();
        std::fs::write(dir.join("sub/notreport.md"), "x").unwrap();
        std::fs::write(dir.join("Dockerfile.dev"), "x").unwrap();
        let outside = folder("remote_out");
        std::fs::write(outside.join("secret.txt"), "x").unwrap();
        std::os::unix::fs::symlink(&outside, dir.join("linked")).unwrap();
        let exec = Remote(super::super::LocalExecutor);
        for (path, standing) in [
            ("it's.txt", Standing::There),
            ("empty.txt", Standing::Empty),
            ("deep.txt", Standing::There),
            ("sub/deep.txt", Standing::There),
            ("blank.txt", Standing::Empty),
            ("list.txt", Standing::There),
            ("Dockerfile", Standing::There),
            ("none.txt", Standing::Missing),
            // Another file's name that ends the same isn't it.
            ("docs/report.md", Standing::Missing),
            ("report.md", Standing::Missing),
            // Past a link out of the folder nothing is looked at.
            ("linked/secret.txt", Standing::Unsure),
            ("linked/none.txt", Standing::Unsure),
            ("secret.txt", Standing::Missing),
        ] {
            assert_eq!(look(&exec, &dir, &file(path)).await, standing, "{path}");
        }
        std::fs::remove_dir_all(&outside).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_note_names_each_file_and_how_it_stands() {
        let missing = [
            (file("a.md"), Standing::Missing),
            (file("b.md"), Standing::Empty),
        ];
        let said = note(&missing, Path::new("/work/app"));
        assert!(
            said.contains("- a.md isn't there\n- b.md is there, but it's empty"),
            "{said}"
        );
        assert_eq!(
            notice(&missing),
            "The model said it was done, but a.md isn't there yet and b.md is empty, so it was asked to check them."
        );
        assert_eq!(
            notice(&missing[..1]),
            "The model said it was done, but a.md isn't there yet, so it was asked to check it."
        );
        assert_eq!(
            notice(&missing[1..]),
            "The model said it was done, but b.md is empty, so it was asked to check it."
        );
        let two = [missing[0].clone(), (file("c.md"), Standing::Missing)];
        assert_eq!(
            notice(&two),
            "The model said it was done, but a.md and c.md aren't there yet, so it was asked to check them."
        );
    }

    #[test]
    fn work_handed_to_another_agent_is_told() {
        let call = |tool: &str| format!(r#"{{"server":"trek-orchestrate","tool":"{tool}"}}"#);
        assert!(hands_on("mcp_call", &call("delegate_task")));
        assert!(hands_on("mcp_call", &call("start_thread")));
        assert!(!hands_on("mcp_call", &call("list_models")));
        assert!(!hands_on("bash", &call("delegate_task")));
        let runs =
            |command: &str| leaves_running(&serde_json::json!({ "command": command }).to_string());
        assert!(runs(
            "(sleep 30; printf x > notes.md) >/dev/null 2>&1 & echo started"
        ));
        assert!(runs("npm start &"));
        assert!(!runs("make && make test 2>&1 | tail"));
        assert!(!runs("make &> log.txt"));
        assert!(!runs("ls"));
        let echo = r#"{"server":"x","tool":"echo","arguments":{"text":"delegate_task"}}"#;
        assert!(!hands_on("mcp_call", echo));
    }
}
