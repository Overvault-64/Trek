//! A tutor's question Trek can't read as one, as the words it was written in.
//!
//! What a learner sees then is the question itself, as text: never the JSON around it, and never
//! what gives the answer away (its key, explanation or solution). The web remote and the iPhone
//! say the same (`questionWords` in `viz-read.js`); `fixtures/study-broken.json` holds both to it.

use crate::visualization::lenient::{self, Node};

/// Said where a question left nothing to read.
pub const UNREADABLE: &str = "*A question was here, but it couldn’t be read.*";

/// What a field is, by its name.
#[derive(PartialEq)]
enum Field {
    /// The question itself.
    Prompt,
    Options,
    /// What gives the answer away.
    Key,
    /// About the question, not part of it.
    About,
    Other,
}

fn field(name: &str) -> Field {
    let name: String = name
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect();
    match name.as_str() {
        "prompt" | "question" | "text" | "q" | "stem" | "body" => Field::Prompt,
        "options" | "choices" | "answers" | "alternatives" => Field::Options,
        "key" | "why" | "hint" | "hints" => Field::Key,
        n if [
            "answer",
            "correct",
            "expected",
            "explan",
            "solution",
            "rationale",
            "reason",
            "rubric",
            "feedback",
        ]
        .iter()
        .any(|k| n.contains(k)) =>
        {
            Field::Key
        }
        "kind" | "card" | "type" | "qtype" | "questiontype" | "format" | "language" | "lang"
        | "difficulty" | "level" | "targets" | "claims" | "target" | "source" | "like" | "from"
        | "id" | "step" | "progress" | "where" => Field::About,
        _ => Field::Other,
    }
}

/// `data`, a question block's body, as far as it can be read.
pub(super) fn read(data: &str) -> Option<Node> {
    lenient::read(&latex_kept(data.trim()), |_| false)
        .root
        .map(hoisted)
}

/// `text` with the backslash doubled before a LaTeX command JSON would read as an escape
/// (`\frac` as a form feed and "rac"), as `as_json` keeps them in a block it can read.
fn latex_kept(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    let mut rest = text;
    while let Some(at) = rest.find('\\') {
        out.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        let end = rest
            .find(|c: char| !c.is_ascii_alphabetic())
            .unwrap_or(rest.len());
        let word = &rest[..end];
        let latex = match word.as_bytes().first() {
            Some(b'b' | b'f') => word.len() > 1,
            Some(b'n' | b't' | b'r') => super::LATEX_NTR.contains(&word),
            _ => false,
        };
        out.push_str(if latex { "\\\\" } else { "\\" });
        // What's escaped is no backslash of its own.
        let next = rest.chars().next().map_or(0, char::len_utf8);
        out.push_str(&rest[..next]);
        rest = &rest[next..];
    }
    out.push_str(rest);
    out
}

/// `node` with the fields that fell into a list put back beside it: `"options": ["3", "4",
/// "answer": "B"` is options never closed, and the answer isn't one of them.
fn hoisted(node: Node) -> Node {
    match node {
        Node::List(items) => Node::List(items.into_iter().map(hoisted).collect()),
        Node::Object(members) => {
            let mut out = Vec::with_capacity(members.len());
            for (name, value) in members {
                let Node::List(items) = value else {
                    out.push((name, hoisted(value)));
                    continue;
                };
                let first = matches!(items.first(), Some(Node::Object(_)) | None);
                let (mut kept, mut fell) = (Vec::new(), Vec::new());
                for item in items {
                    match item {
                        Node::Object(members) if !first => fell.extend(members),
                        item => kept.push(hoisted(item)),
                    }
                }
                out.push((name, Node::List(kept)));
                out.extend(fell);
            }
            Node::Object(out)
        }
        node => node,
    }
}

/// `["4" "5"]`, its comma left out, reads as one string with quotes in it (`as_json`): its two
/// again. Not a string with quotes of its own (`the "big" "bad" wolf`).
pub(super) fn split_run_together(value: &mut serde_json::Value) {
    use serde_json::Value;
    match value {
        Value::Array(items) => {
            let mut out = Vec::with_capacity(items.len());
            for mut item in std::mem::take(items) {
                let parts = item.as_str().map(run_together).unwrap_or_default();
                if parts.len() > 1 {
                    out.extend(parts.into_iter().map(Value::String));
                } else {
                    split_run_together(&mut item);
                    out.push(item);
                }
            }
            *items = out;
        }
        Value::Object(members) => members.values_mut().for_each(split_run_together),
        _ => {}
    }
}

/// `4" "5` as "4" and "5"; nothing for text that isn't strings run together.
fn run_together(text: &str) -> Vec<String> {
    let parts: Vec<&str> = text.split('"').collect();
    // Between every two, the space where the comma was.
    let whole = parts.len() > 1
        && parts.len() % 2 == 1
        && parts.iter().enumerate().all(|(i, part)| {
            let gap = part.chars().all(char::is_whitespace) && !part.is_empty();
            if i % 2 == 1 {
                gap
            } else {
                !part.trim().is_empty()
            }
        });
    if whole {
        parts.into_iter().step_by(2).map(str::to_string).collect()
    } else {
        Vec::new()
    }
}

/// The words of `data`, a question block's body, as Markdown: the question, then its options
/// lettered. `None` when there's nothing to show.
pub fn words(data: &str) -> Option<String> {
    let mut out = Vec::new();
    if let Some(root) = read(data) {
        gather(&root, &mut out);
    }
    if !out.is_empty() {
        return Some(out.join("\n\n"));
    }
    prose(data)
}

fn gather(node: &Node, out: &mut Vec<String>) {
    match node {
        // A list of questions: the first that says something.
        Node::List(items) => {
            for item in items {
                let found = out.len();
                gather(item, out);
                if out.len() > found {
                    return;
                }
            }
        }
        Node::Object(members) => {
            for wanted in [Field::Prompt, Field::Other, Field::Options] {
                for (name, value) in members {
                    if field(name) != wanted {
                        continue;
                    }
                    match (&wanted, value) {
                        (Field::Options, Node::List(items)) => letter(items.iter(), out),
                        (Field::Options, Node::Object(m)) => letter(m.iter().map(|(_, v)| v), out),
                        (_, Node::Text(t)) => push(t, out),
                        (_, Node::Object(_) | Node::List(_)) => gather(value, out),
                        _ => {}
                    }
                }
            }
        }
        _ => {}
    }
}

fn push(text: &str, out: &mut Vec<String>) {
    let text = text.trim();
    if !text.is_empty() {
        out.push(text.to_string());
    }
}

fn letter<'a>(options: impl Iterator<Item = &'a Node>, out: &mut Vec<String>) {
    let options = options.filter_map(option).collect::<Vec<_>>();
    for (i, option) in super::tidy_options(options).iter().enumerate() {
        let key = char::from(b'A' + (i as u8 % 26));
        out.push(format!("{key}. {option}"));
    }
}

fn option(node: &Node) -> Option<String> {
    let text = match node {
        Node::Text(t) => t.trim().to_string(),
        Node::Number(_, written) => written.clone(),
        Node::Bool(b) => b.to_string(),
        // Its own text, not whether it's the right one.
        Node::Object(members) => ["text", "label", "option", "content", "value", "choice"]
            .iter()
            .find_map(|wanted| {
                members.iter().find_map(|(name, value)| match value {
                    Node::Text(t) if name.eq_ignore_ascii_case(wanted) => {
                        Some(t.trim().to_string())
                    }
                    _ => None,
                })
            })?,
        _ => return None,
    };
    (!text.is_empty()).then_some(text)
}

/// A question written as plain words, up to where it gives its answer.
fn prose(data: &str) -> Option<String> {
    let data = data.trim();
    if data.contains('{') || data.starts_with(['[', '"', '“', '\'']) {
        return None;
    }
    let kept: Vec<&str> = data
        .lines()
        .take_while(|line| {
            line.split_once([':', '='])
                .is_none_or(|(name, _)| name.len() > 40 || field(name) != Field::Key)
        })
        .collect();
    let kept = kept.join("\n").trim().to_string();
    (!kept.is_empty()).then_some(kept)
}

#[cfg(test)]
mod tests {
    use super::super::{Question, expand_cards_done};
    use super::*;

    #[test]
    fn only_strings_run_together_are_split() {
        assert_eq!(run_together("4\" \"5"), ["4", "5"]);
        assert_eq!(run_together("4\" \"5\"\n\"6"), ["4", "5", "6"]);
        for one in [
            "4",
            "",
            "the \"big\" \"bad\" wolf",
            "a \"b\" c",
            "\"a\" \"b\"",
        ] {
            assert!(run_together(one).is_empty(), "{one}");
        }
    }

    /// Each block in the fixture: whether it's asked as a question, and its words if not.
    #[test]
    fn every_broken_question_is_asked_or_says_its_words() {
        let cases: Vec<serde_json::Value> =
            serde_json::from_str(include_str!("../../fixtures/study-broken.json")).unwrap();
        assert!(cases.len() >= 12);
        for case in &cases {
            let name = case["name"].as_str().unwrap();
            let block = case["block"].as_str().unwrap();
            let asked = Question::read(block);
            assert_eq!(asked.is_some(), case["asked"] == true, "{name}: {asked:?}");
            let said = words(block);
            assert_eq!(
                said.as_deref(),
                case["words"].as_str(),
                "{name}, in its words"
            );
            // However it shows, nothing around it and nothing that gives it away does.
            let answer = format!("Before.\n\n```trek-study\n{block}\n```\n\nAfter.");
            let shown = expand_cards_done(&answer).unwrap();
            if let Some(asked) = &asked {
                let said = said.as_deref().unwrap();
                assert_eq!(asked.markdown().replace("**", ""), said, "{name}");
            } else {
                assert!(
                    !shown.contains("SECRET") && !shown.contains("\":") && !shown.contains("```"),
                    "{name}: {shown}"
                );
                assert!(
                    shown.contains(said.as_deref().unwrap_or(UNREADABLE)),
                    "{name}"
                );
            }
            assert!(shown.starts_with("Before.") && shown.ends_with("After."));
        }
    }
}
