//! Whether the files a message named are there once the model says it's done. Weak models save
//! their work under another name, or describe it instead of writing it; the session tells them
//! once (`note`). A wrong note costs more than a missed one, so in doubt there is none.
//!
//! `Request::of` takes the files named that aren't in the folder as the message arrives, `saw`
//! follows what the calls do about them, and `suspects` gives those with a sign of going astray:
//! - a `write_file` at that very path failed;
//! - the answer speaks of the file, and one the message didn't name was written instead;
//! - a sentence starts with "create", "write" or "save" (`asks`, the only part that reads English)
//!   and the answer speaks of the file or of none at all ("Done.").

use super::executor::ToolExecutor;
use super::search;
use serde_json::Value;
use std::path::Path;
use std::time::{Duration, Instant};
use trek_core::file_kind::FileKind;
use trek_i18n::{Said, said};

/// The files a message named that weren't there when it came.
#[derive(Debug, Clone, Default)]
pub struct Request {
    files: Vec<Named>,
    /// The message in lowercase.
    said: String,
    /// It speaks of somewhere else too ("/tmp/x", "~/notes"), where its short names may belong.
    elsewhere: bool,
}

/// One of them, and what the turn's calls have done about it.
#[derive(Debug, Clone, Default)]
struct Named {
    /// As the user named it, relative to the session's folder.
    path: String,
    /// The message plainly asks for it (`asks`).
    asked: bool,
    /// Writing it failed, or went through in the end: then it's only gone on purpose.
    failed: bool,
    written: bool,
    /// A command, or what was written to another file, names it: it may be a program's own.
    used: bool,
    /// It was made with nothing in it on purpose.
    blank: bool,
    /// Another file was written that may be this one.
    astray: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    There,
    Missing,
    Empty,
    /// Not to be told without looking outside the session's folder, or for too long.
    Unsure,
}

/// A message with more in it, or more files named, is a document rather than a request.
const MAX_MESSAGE: usize = 30_000;
const MAX_FILES: usize = 12;
/// Kinds of file `FileKind` doesn't know.
const PLAIN: &str = " txt csv tsv log pdf docx xlsx xml ipynb ";
/// Libraries named like files.
const LIBRARIES: &str = " node.js next.js vue.js three.js d3.js react.js ";

impl Request {
    pub async fn of(message: &str, exec: &dyn ToolExecutor, cwd: &Path) -> Request {
        let mut request = Request::read(message, cwd);
        if exec.is_local() {
            let new = |f: &Named| cwd.join(&f.path).symlink_metadata().is_err();
            request.files.retain(new);
            return request;
        }
        // A slow sandbox doesn't hold the message up: what isn't known in time isn't followed.
        let looks = request.files.iter().map(|f| look(exec, cwd, &f.path));
        let looks = tokio::time::timeout(LOOK_FOR, futures::future::join_all(looks)).await;
        let mut stands = looks.unwrap_or_default().into_iter();
        request
            .files
            .retain(|_| stands.next() == Some(Standing::Missing));
        request
    }

    /// Every file `message` names in `cwd`, there or not.
    fn read(message: &str, cwd: &Path) -> Request {
        let text = within(request_of(message), cwd);
        let (names, elsewhere) = names(&text);
        if text.len() > MAX_MESSAGE || names.len() > MAX_FILES {
            return Request::default();
        }
        let named = |path: String| Named {
            asked: !elsewhere && asks(&text, &path),
            path,
            ..Named::default()
        };
        Request {
            files: names.into_iter().map(named).collect(),
            said: text.to_lowercase(),
            elsewhere,
        }
    }

    /// Takes note of a finished call.
    pub fn saw(&mut self, tool: &str, args: &str, ok: bool, cwd: &Path) {
        let call: Value = serde_json::from_str(args).unwrap_or_default();
        // Another agent, or a command left running by the shell's own `&`, may yet make them.
        let hands = ["delegate_task", "start_thread", "send_to_thread", "handoff"];
        let handed_on = ok && tool == "mcp_call" && hands.iter().any(|t| call["tool"] == **t);
        let command = call["command"].as_str().unwrap_or_default();
        let runs_on = command.replace("&&", "").replace(">&", "").contains('&');
        if handed_on || tool == "bash" && runs_on {
            self.files.clear();
        }
        let at = within(call["path"].as_str().unwrap_or_default(), cwd).to_lowercase();
        let at = at.strip_prefix("./").unwrap_or(&at);
        // As it came and as read: a name may be escaped in it ("\u00e9").
        let (name, args) = (last(at), format!("{args}{call}").to_lowercase());
        for f in &mut self.files {
            let path = f.path.to_lowercase();
            let own = last(&path);
            if tool != "write_file" {
                f.used |= args.contains(own) && (ok || tool == "bash");
                f.blank |= args.contains(own) && args.contains("touch ");
            } else if at == path {
                f.written |= ok;
                f.failed = !f.written;
                f.blank = call["content"] == "";
            } else if ok {
                // Put outside the folder by its name, other than for a moment, it was meant to be.
                let meant = is_elsewhere(at) && !at.contains("/tmp/");
                let other = !self.said.contains(name) && extension(name) == extension(own);
                f.astray |= name == own || other;
                f.used |= meant && name == own || name != own && args.contains(own);
            }
        }
    }

    /// The files to look for, now that the model has ended with `answer`.
    pub fn suspects(&self, answer: &str) -> Vec<String> {
        if self.files.is_empty() || holds_back(answer) {
            return Vec::new();
        }
        let names_none = names(answer).0.is_empty();
        let answer = answer.to_lowercase();
        let suspects = self.files.iter().filter(|f| {
            let spoken_of = answer.contains(last(&f.path.to_lowercase()));
            let astray = f.astray && !self.elsewhere && spoken_of;
            f.failed || astray || f.asked && (spoken_of || names_none)
        });
        suspects.map(|f| f.path.clone()).collect()
    }

    /// Whether a suspect that stands so is one to speak of.
    pub fn counts(&self, path: &str, standing: Standing) -> bool {
        let mut files = self.files.iter().filter(|f| f.path == path);
        match standing {
            Standing::Missing => files.any(|f| f.failed || !f.written && !f.used),
            Standing::Empty => files.any(|f| !f.blank) && !self.said.contains("empty"),
            Standing::There | Standing::Unsure => false,
        }
    }
}

/// A message's own words, out of Trek's recap or frame. None for a command or work sent elsewhere.
fn request_of(message: &str) -> &str {
    let text = message.rsplit("</recap>").next().unwrap_or(message).trim();
    let sent_on = text.contains("<trek-consult");
    if sent_on || text.starts_with('/') || trek_core::orchestrate::is_wake(text) {
        return "";
    }
    let (_, task) = text.split_once("\n\n<task>\n").unwrap_or_default();
    let task = task.strip_suffix("\n</task>").unwrap_or(text);
    trek_core::lineage::handoff_brief(text).unwrap_or(task)
}

/// `text` with `/` in its paths, those in `cwd` relative to it.
fn within(text: &str, cwd: &Path) -> String {
    let folder = format!("{}/", cwd.display()).replace('\\', "/");
    // Not in the middle of another path: "old/work/app/a.md" isn't in "/work/app".
    let mut text = format!(" {}", text.replace('\\', "/"));
    for before in [' ', '\n', '`', '"', '\'', '('] {
        text = text.replace(&format!("{before}{folder}"), &format!("{before}./"));
    }
    text.split_off(1)
}

fn is_elsewhere(path: &str) -> bool {
    path.starts_with(['/', '~']) && path.len() > 2
        || path.starts_with("../")
        || path.get(1..3) == Some(":/")
}

fn last(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn extension(name: &str) -> &str {
    let (stem, ext) = name.rsplit_once('.').unwrap_or_default();
    if stem.is_empty() { "" } else { ext }
}

/// The files `text` names, as relative paths, and whether it names somewhere else as well.
fn names(text: &str) -> (Vec<String>, bool) {
    let mut words: Vec<&str> = Vec::new();
    for (i, part) in text.split(['`', '"', '\n']).enumerate() {
        // A name with a space in it has to be quoted.
        if i > 0 && part.split(' ').count() < 5 && part.matches(['.', '/']).count() == 1 {
            words.push(part);
        }
        words.extend(part.split(|c: char| {
            c.is_whitespace() || "()[]{}<>,;|=\u{201c}\u{201d}\u{2019}".contains(c)
        }));
    }
    let (mut found, mut elsewhere) = (Vec::<String>::new(), false);
    for word in words {
        let word = word
            .trim_start_matches(['*', '\''])
            .trim_end_matches(['.', ':', '!', '?', '*', '\'']);
        let word = word.strip_prefix("./").unwrap_or(word);
        elsewhere |= is_elsewhere(word);
        // "my list.txt" isn't "list.txt" as well.
        let more = format!(" {word}");
        let had = found.iter().any(|f| f == word || f.ends_with(&more));
        if !had && is_file(word) {
            found.push(word.to_string());
        }
    }
    (found, elsewhere)
}

/// Whether `path` reads as one particular file's: "notes.md" and "src/api.ts", but not
/// "example.com", "*.log", "a.yml/b.yml", or "OUT/notes.md", whose folder stands for another.
fn is_file(path: &str) -> bool {
    let known = |name: &str| {
        let ext = extension(name).to_lowercase();
        FileKind::of(name) != FileKind::Other && !ext.is_empty()
            || PLAIN.contains(&format!(" {ext} "))
    };
    let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
    let first = folder.split('/').next().unwrap_or_default();
    known(name)
        && !is_elsewhere(path)
        && !folder.split('/').any(known)
        && !(first.len() > 1 && first.chars().all(|c| c.is_ascii_uppercase()))
        && !path.contains(|c: char| "*?$={}<>:@#%".contains(c))
        && !path.contains("YYYY")
        && !LIBRARIES.contains(&format!(" {} ", name.to_lowercase()))
}

/// Whether a sentence of `text` starts with "create", "write" or "save" and comes to `name` within
/// three words. A list, a heading, a quote or code, and what follows it, isn't read.
fn asks(text: &str, name: &str) -> bool {
    let shown =
        |l: &str| l.starts_with("  ") || l.starts_with(|c| "#><-*`\t0123456789".contains(c));
    let plain: Vec<&str> = text.lines().take_while(|l| !shown(l)).collect();
    let plain = plain.join("\n").replace(". ", ".\n").replace("? ", "?\n");
    plain.lines().any(|sentence| {
        let words = |s: &str| -> Vec<String> {
            let words = s.split(|c: char| c.is_whitespace() || "`\",".contains(c));
            let words = words.map(|w| w.trim_matches('.').to_lowercase());
            words.filter(|w| !w.is_empty() && w != "please").collect()
        };
        let any = |list: &str, of: &[String]| of.iter().any(|w| list.contains(&format!(" {w} ")));
        let before = words(sentence.split_once(name).unwrap_or_default().0);
        any(" create write save ", &before[..before.len().min(1)])
            && before.len() < 5
            && !any(" for of mode ", &before)
            && !any(" or if unless each not ", &words(sentence))
            && !sentence.trim_end().ends_with('?')
            && !sentence.contains(&format!("{name}:"))
    })
}

/// Messages that only pick up where the last one was cut off: what that one asked for still holds.
pub fn picks_up(message: &str) -> bool {
    use trek_core::interrupted::note;
    let (waiting, stopped) = (note(true), note(false));
    let said = message.trim().trim_end_matches(waiting.trim());
    let said = said.trim_end_matches(stopped.trim()).trim().to_lowercase();
    matches!(
        said.trim_end_matches(['.', '!']),
        "continue" | "go on" | "keep going" | "resume" | "resume working" | "try again"
    )
}

/// Whether the model's last words ask something or say the work isn't done: the user's to answer.
pub fn holds_back(text: &str) -> bool {
    let text = text.replace('\u{2019}', "'").to_lowercase();
    let own_up = "i can't|i cannot|i couldn't|i could not|unable to|i didn't create|i didn't write";
    let last = text.trim_end_matches(|c: char| c.is_whitespace() || "*_)".contains(c));
    last.ends_with('?') || own_up.split('|').any(|said| text.contains(said))
}

/// What the model is told, once, when files it was asked for aren't there.
pub fn note(missing: &[(String, Standing)], cwd: &Path) -> String {
    let list = missing.iter().map(|(path, standing)| match standing {
        Standing::Empty => format!("- {path} is there, but it's empty"),
        _ => format!("- {path} isn't there"),
    });
    format!(
        "Before you finish, Trek checked {} for the files the user named:\n{}\n\nIf you saved one under another name or somewhere else, put it at that exact path. If you only described it, write it now. If the request doesn't need it after all, change nothing and say why in a sentence.",
        cwd.display(),
        list.collect::<Vec<_>>().join("\n")
    )
}

/// The user's line about the same.
pub fn notice(missing: &[(String, Standing)]) -> Said {
    let stands: Vec<Said> = missing
        .iter()
        .map(|(path, standing)| match standing {
            Standing::Empty => said!("notice-file-empty", path = path),
            _ => said!("notice-file-missing", path = path),
        })
        .collect();
    said!(
        "notice-asked-to-check",
        files = crate::listed(&stands).unwrap_or_default()
    )
}

/// How long one look may take, and how many files and folders it may pass.
const LOOK_FOR: Duration = Duration::from_secs(5);
const LOOK_AT: usize = 100_000;

/// How the file at `wanted` stands in `cwd`. Reads no file: sizes and names only. One of that
/// name further in will do: "Create Button.tsx" may well mean among the other components.
pub async fn look(exec: &dyn ToolExecutor, cwd: &Path, wanted: &str) -> Standing {
    if exec.is_local() {
        let (cwd, wanted) = (cwd.to_path_buf(), wanted.to_string());
        let look = tokio::task::spawn_blocking(move || look_here(&cwd, &wanted));
        return look.await.unwrap_or(Standing::Unsure);
    }
    let (folder, _) = wanted.rsplit_once('/').unwrap_or((".", wanted));
    // A link on the way may lead out of the folder: nothing past one is looked at, and `find`
    // follows none. A search that failed part way says nothing about what it didn't reach.
    let command = format!(
        "here=$(pwd -P) || exit 1
if there=$(cd {folder} 2>/dev/null && pwd -P); then
  case \"$there/\" in \"${{here%/}}/\"*) ;; *) exit 1;; esac
  if [ -h {path} ] || [ -d {path} ] || [ -s {path} ]; then echo there; exit 0; fi
  if [ -e {path} ]; then echo empty; exit 0; fi
elif [ -h {folder} ]; then exit 1; fi
found=$(find . -name .git -prune -o -name node_modules -prune -o -ipath {further} -print 2>/dev/null) || exit 1
if [ -n \"$found\" ]; then echo there; else echo missing; fi",
        folder = search::quote(&format!("./{folder}")),
        path = search::quote(&format!("./{wanted}")),
        further = search::quote(&format!("*/{wanted}")),
    );
    let ran = exec.exec(&command, cwd, Some(LOOK_FOR)).await;
    let ran = ran.ok().filter(|r| r.success());
    match ran.as_ref().map_or("", |r| r.stdout.trim()) {
        "there" => Standing::There,
        "missing" => Standing::Missing,
        "empty" => Standing::Empty,
        _ => Standing::Unsure,
    }
}

fn look_here(cwd: &Path, wanted: &str) -> Standing {
    let Ok(root) = cwd.canonicalize() else {
        return Standing::Unsure;
    };
    let path = root.join(wanted);
    // A folder on the way may be a link out of the session's folder: nothing past it is looked at.
    let parent = path.ancestors().skip(1).find_map(|p| p.canonicalize().ok());
    if !parent.is_some_and(|p| p.starts_with(&root)) {
        return Standing::Unsure;
    }
    match std::fs::symlink_metadata(&path) {
        Ok(m) if m.is_file() && m.len() == 0 => return Standing::Empty,
        Ok(_) => return Standing::There,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Standing::Unsure,
    }
    let home = trek_core::paths::home();
    if home.canonicalize().unwrap_or(home).starts_with(&root) {
        // The whole home folder (or the disk) is no project, and walking it has macOS ask the user
        // about their Documents and Photos.
        return Standing::Unsure;
    }
    let further = format!("/{}", wanted.to_lowercase());
    let started = Instant::now();
    let walk = ignore::WalkBuilder::new(&root)
        .standard_filters(false)
        .filter_entry(|e| e.file_name() != ".git" && e.file_name() != "node_modules")
        .build();
    let mut unread = false;
    for (seen, entry) in walk.enumerate() {
        if seen >= LOOK_AT || started.elapsed() > LOOK_FOR {
            return Standing::Unsure;
        }
        let at = entry.map(|e| e.path().to_string_lossy().to_lowercase());
        // What couldn't be looked in may hold it.
        unread |= at.is_err();
        if at.is_ok_and(|at| at.replace('\\', "/").ends_with(&further)) {
            return Standing::There;
        }
    }
    if unread {
        Standing::Unsure
    } else {
        Standing::Missing
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const CWD: &str = "/work/app";

    /// What's said to be missing after a turn: `message`, the calls made (tool, arguments, whether
    /// it went through), and the answer. Nothing but what `write_file` put there is.
    fn missing(message: &str, calls: &[(&str, Value, bool)], answer: &str) -> Vec<String> {
        let mut request = Request::read(message, Path::new(CWD));
        let mut there = Vec::new();
        for (tool, args, ok) in calls {
            request.saw(tool, &args.to_string(), *ok, Path::new(CWD));
            if *tool == "write_file" && *ok {
                there.push(args["path"].as_str().unwrap_or_default().to_string());
            }
        }
        let mut suspects = request.suspects(answer);
        suspects.retain(|s| !there.contains(s) && request.counts(s, Standing::Missing));
        suspects
    }

    fn write(path: &str, content: &str) -> (&'static str, Value, bool) {
        (
            "write_file",
            json!({ "path": path, "content": content }),
            true,
        )
    }

    fn named(message: &str) -> Vec<String> {
        let files = Request::read(message, Path::new(CWD)).files;
        files.into_iter().map(|f| f.path).collect()
    }

    #[test]
    fn files_are_found_by_their_names_in_any_language() {
        for (message, files) in [
            ("Create a.txt, and b.txt.", &["a.txt", "b.txt"][..]),
            (
                "Schreibe einen kurzen Bericht in bericht.md",
                &["bericht.md"],
            ),
            (
                "\u{8bf7}\u{628a}\u{7ed3}\u{679c}\u{5199}\u{5230} `docs/\u{7ed3}\u{679c}.md`",
                &["docs/\u{7ed3}\u{679c}.md"],
            ),
            (
                "Cr\u{e9}e \u{ab} src/app.ts \u{bb} et __init__.py !",
                &["src/app.ts", "__init__.py"],
            ),
            ("Write the answer to \"my answer.txt\"", &["my answer.txt"]),
            ("Create /work/app/src/new.rs", &["src/new.rs"]),
            ("Create src\\new.rs", &["src/new.rs"]),
            (
                "Create old/work/app/new.rs and 'a.md'",
                &["old/work/app/new.rs", "a.md"],
            ),
            // Not files, or not one in particular.
            (
                "Create a Next.js app like example.com, version 1.2.3, e.g. User.Profile",
                &[],
            ),
            ("Create <name>.md, *.log, report-YYYY.md and $OUT/a.md", &[]),
            (
                "See https://example.com/create/hello.txt and a.yml/b.yml",
                &[],
            ),
            // Somewhere else, or a folder's short name.
            (
                "Write ~/notes.txt, /etc/app.toml, ../other/a.txt and AUD/pages.md",
                &[],
            ),
        ] {
            assert_eq!(named(message), files, "{message}");
        }
        let many: Vec<String> = (0..20).map(|i| format!("f{i}.txt")).collect();
        assert!(named(&many.join(" ")).is_empty());
        assert!(named(&format!("Create x.txt. {}", "word ".repeat(7_000))).is_empty());
    }

    /// Whatever the language and the wording, what the calls did says it.
    #[test]
    fn work_that_went_astray_is_told_from_what_was_done() {
        for message in [
            "Read sales.csv and put the total per region in out/totals.json.",
            "Lies sales.csv und speichere die Summen als out/totals.json",
            "sales.csv \u{3092}\u{8aad}\u{3093}\u{3067} out/totals.json \u{306b}\u{4fdd}\u{5b58}",
            "I need out/totals.json",
        ] {
            let wanted = ["out/totals.json"];
            let failed = (
                "write_file",
                json!({ "path": "/work/app/out/totals.json" }),
                false,
            );
            assert_eq!(missing(message, &[failed.clone()], "OK."), wanted);
            let fixed = [failed, write("out/totals.json", "{}")];
            assert!(missing(message, &fixed, "OK.").is_empty());
            // Another name, another folder, or somewhere temporary.
            for put in [
                "out/total_by_region.json",
                "totals.json",
                "/tmp/totals.json",
            ] {
                let calls = [write(put, "{}")];
                assert_eq!(
                    missing(message, &calls, "\u{2713} out/totals.json"),
                    wanted,
                    "{put}"
                );
            }
            // Nothing of the sort was written, or the answer is about something else.
            let other = [write("src/main.py", "print(1)")];
            assert!(missing(message, &other, "\u{2713} out/totals.json").is_empty());
            let said = [write("out/total_by_region.json", "{}")];
            assert!(missing(message, &said, "See out/total_by_region.json").is_empty());
        }
    }

    /// Only the words tell when nothing was done at all.
    #[test]
    fn a_plain_request_is_enough_when_nothing_was_done() {
        for (message, file) in [
            ("Create hello.txt", "hello.txt"),
            (
                "Please create a file called `poem.txt` with a haiku in it.",
                "poem.txt",
            ),
            ("Write it up. Save it as poem.txt.", "poem.txt"),
            (
                "Fix the bug in the parser. Write the cause to FIX.md.",
                "FIX.md",
            ),
            (
                "Create report.md. Don't change any other files.",
                "report.md",
            ),
            ("Create notes.md with:\n- one\n- two", "notes.md"),
        ] {
            assert_eq!(missing(message, &[], "Done."), [file], "{message}");
            assert_eq!(
                missing(message, &[], &format!("I've created {file}.")),
                [file]
            );
            // It speaks of other files, or owns up.
            assert!(missing(message, &[], "It's in other.txt.").is_empty());
            assert!(missing(message, &[], "I couldn't write it.").is_empty());
            // Made and taken away again, by a command, or handed on.
            assert!(missing(message, &[write(file, "x")], "Done.").is_empty());
            let command = json!({ "command": format!("echo x > {file}; rm {file}") });
            assert!(missing(message, &[("bash", command, true)], "Done.").is_empty());
            for (tool, args) in [
                ("mcp_call", json!({ "tool": "delegate_task" })),
                (
                    "bash",
                    json!({ "command": "npm run report >/dev/null 2>&1 & echo started" }),
                ),
            ] {
                assert!(missing(message, &[(tool, args, true)], "Done.").is_empty());
            }
            let refused = ("mcp_call", json!({ "tool": "delegate_task" }), false);
            assert_eq!(missing(message, &[refused], "Done."), [file]);
            let runs = json!({ "command": "make && make test 2>&1 | tail" });
            assert_eq!(missing(message, &[("bash", runs, true)], "Done."), [file]);
        }
        assert_eq!(
            missing(
                "Create index.html, style.css and app.js",
                &[write("index.html", "x")],
                "Done."
            ),
            ["style.css", "app.js"]
        );
    }

    /// Each of these names a file nobody is asking this agent to make, or leaves it unsure. None
    /// is spoken of, whether something else was written or nothing was, and whether the answer
    /// names the file or not. The files aren't there in any of them, though many would be.
    #[test]
    fn anything_less_than_a_plain_request_is_left_alone() {
        // "Done." after no call at all: these weren't done either, so a word about it is fair.
        const CLAIMED: &[&str] = &[
            "Write `AUD/areas/pages.md` and `pages.findings.json` after every finding",
            "Write package.json scripts for linting",
            "Create test.txt, read it back, then delete it",
            "Create out.csv to check the export works. Remove it afterwards.",
            "Write the plan to plan.md and then rename it",
            "Create a temporary file scratch.txt to test writing",
            "Write a program. It reads numbers. Save the results to results.txt",
            "Create notes.txt on my Desktop",
            "Create notes.txt in another repo",
        ];
        let mut loud = Vec::new();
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
            let files = named(message).join(" and ");
            for answer in ["Done.", &format!("Done, see {files}.")] {
                let program = [write("main.py", &format!("# {files}"))];
                for calls in [&[][..], &program] {
                    let said = missing(message, calls, answer);
                    assert!(
                        said.is_empty() || calls.is_empty(),
                        "{message} | {answer} | {said:?}"
                    );
                    if !said.is_empty() && !loud.contains(&message) {
                        loud.push(message);
                    }
                }
            }
        }
        assert_eq!(loud, CLAIMED);
    }

    /// Whatever is typed, reading it never fails: cut off anywhere, in any mix.
    #[test]
    fn no_message_trips_the_reader() {
        let words: Vec<&str> = "create write it to a.txt b.py `c d.md` \" ' ` ( : , . ? - 1. # > <b> ``` \u{2019} \u{e9}t\u{e9}.md \u{130}.md ../ /x ~ ./ \\ C:\\a.txt".split(' ').chain(["\n"]).collect();
        // A fixed sequence (an LCG), so a failure can be had again.
        let mut n = 7u64;
        for _ in 0..20_000 {
            let mut message = String::new();
            for _ in 0..(n >> 33) % 9 {
                n = n.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                message.push_str(words[((n >> 33) % words.len() as u64) as usize]);
                message.push_str([" ", ""][(n >> 40 & 3 == 0) as usize]);
            }
            n = n.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            missing(&message, &[write(&message, &message)], &message);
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
        assert_eq!(missing(&task, &[], "Done."), ["findings.md"]);
        // The recap before a message says what was asked earlier.
        let recap = "<recap>\nUser: create old.txt\n</recap>\n\nCreate new.txt";
        assert_eq!(named(recap), ["new.txt"]);
        let brief = trek_core::lineage::handoff_prompt("Create next.md", None);
        assert_eq!(missing(&brief, &[], "Done."), ["next.md"]);
        // Trek's own words, a command, and a message that asks other models first.
        for message in [
            "[Trek] Sub-agent done. Create x.txt",
            "/create x.txt",
            "Create x.txt\n\n<trek-consult style=\"advise\">\n</trek-consult>",
        ] {
            assert!(named(message).is_empty(), "{message}");
        }
    }

    #[test]
    fn a_name_is_known_however_its_escaped() {
        let mut request = Request::read("Create \u{e9}t\u{e9}.md", Path::new(CWD));
        let command = r#"{"command":"./make.sh \u00e9t\u00e9.md"}"#;
        request.saw("bash", command, true, Path::new(CWD));
        assert!(!request.counts("\u{e9}t\u{e9}.md", Standing::Missing));
    }

    /// Only a file that came out empty by accident is spoken of.
    #[test]
    fn an_empty_file_may_be_meant() {
        let empty = |message: &str, tool: &str, args: Value| {
            let mut request = Request::read(message, Path::new(CWD));
            request.saw(tool, &args.to_string(), true, Path::new(CWD));
            let suspects = request.suspects("Done.");
            suspects.iter().any(|s| request.counts(s, Standing::Empty))
        };
        let write = |args| empty("Create notes.txt", "write_file", args);
        assert!(!write(json!({ "path": "notes.txt", "content": "" })));
        assert!(write(json!({ "path": "notes.txt" })));
        let bash = |command: &str| empty("Create notes.txt", "bash", json!({ "command": command }));
        assert!(!bash("touch notes.txt"));
        let printed = json!({ "command": "printf '' > notes.txt" });
        assert!(!empty("Create an empty notes.txt", "bash", printed));
        assert!(bash("python gen.py > notes.txt"));
    }

    /// What's there when the message comes isn't asked after, whatever it says.
    #[tokio::test]
    async fn files_already_there_are_left_out() {
        let dir = folder("there");
        std::fs::write(dir.join("old.txt"), "x").unwrap();
        // The sandbox's shell is a POSIX one, which not every Windows computer has.
        let sandbox = cfg!(unix).then_some(&Remote as &dyn ToolExecutor);
        for exec in [&super::super::LocalExecutor as &dyn ToolExecutor]
            .into_iter()
            .chain(sandbox)
        {
            let request = Request::of("Create old.txt and it's.txt, new.txt", exec, &dir).await;
            let files: Vec<_> = request.files.iter().map(|f| f.path.as_str()).collect();
            assert_eq!(files, ["it's.txt", "new.txt"]);
        }
        std::fs::remove_dir_all(&dir).unwrap();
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

    /// A sandbox: only its shell is there to ask.
    struct Remote;
    impl ToolExecutor for Remote {
        fn exec<'a>(
            &'a self,
            command: &'a str,
            cwd: &'a Path,
            timeout: Option<Duration>,
        ) -> futures::future::BoxFuture<'a, anyhow::Result<super::super::executor::ExecOutput>>
        {
            super::super::LocalExecutor.exec(command, cwd, timeout)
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

    fn folder(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("trek_asked_{name}_{}", super::super::next_id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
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
        write("report_final.md", "x");
        std::fs::create_dir_all(dir.join("folder.d.md")).unwrap();
        let at = |p: &str| look_here(&dir, p);
        assert_eq!(at("there.txt"), Standing::There);
        assert_eq!(at("empty.txt"), Standing::Empty);
        // Further in, under the same name and folders.
        assert_eq!(at("Button.tsx"), Standing::There);
        assert_eq!(at("src/Button.tsx"), Standing::There);
        assert_eq!(at("lib/Button.tsx"), Standing::Missing);
        assert_eq!(at("notes.md"), Standing::There);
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
        assert_eq!(look_here(&dir, "linked/secret.txt"), Standing::Unsure);
        assert_eq!(look_here(&dir, "linked/none.txt"), Standing::Unsure);
        assert_eq!(look_here(&dir, "secret.txt"), Standing::Missing);
        assert_eq!(
            look_here(Path::new("/"), "no-such-file-anywhere.txt"),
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
            assert_eq!(look_here(&dir, "none.txt"), Standing::Unsure);
            assert_eq!(look_here(&dir, "here.txt"), Standing::There);
        }
        std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// In a sandbox the same is asked through its shell.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_sandbox_is_asked_through_its_shell() {
        let dir = folder("remote");
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("it's.txt"), "x").unwrap();
        std::fs::write(dir.join("empty.txt"), "").unwrap();
        std::fs::write(dir.join("sub/deep.txt"), "x").unwrap();
        std::fs::write(dir.join("sub/notreport.md"), "x").unwrap();
        let outside = folder("remote_out");
        std::fs::write(outside.join("secret.txt"), "x").unwrap();
        std::os::unix::fs::symlink(&outside, dir.join("linked")).unwrap();
        for (path, standing) in [
            ("it's.txt", Standing::There),
            ("empty.txt", Standing::Empty),
            ("deep.txt", Standing::There),
            ("sub/deep.txt", Standing::There),
            ("none.txt", Standing::Missing),
            // Another file's name that ends the same isn't it.
            ("docs/report.md", Standing::Missing),
            ("report.md", Standing::Missing),
            // Past a link out of the folder nothing is looked at.
            ("linked/secret.txt", Standing::Unsure),
            ("linked/none.txt", Standing::Unsure),
            ("secret.txt", Standing::Missing),
        ] {
            assert_eq!(look(&Remote, &dir, path).await, standing, "{path}");
        }
        std::fs::remove_dir_all(&outside).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_note_names_each_file_and_how_it_stands() {
        let missing = [
            ("a.md".to_string(), Standing::Missing),
            ("b.md".to_string(), Standing::Empty),
        ];
        let said = note(&missing, Path::new(CWD));
        assert!(
            said.contains("- a.md isn't there\n- b.md is there, but it's empty"),
            "{said}"
        );
        assert_eq!(
            notice(&missing),
            "The model said it was done, but a.md isn't there yet and b.md is empty, so it was asked to check."
        );
    }
}
