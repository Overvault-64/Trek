//! What a draft says that its sources don't: its numbers (years, figures, amounts) and its names
//! (employers, places, tools), looked for in the CV, the owner's own words and the job. It's a
//! help, not a judge: it finds the date and the employer a model made up, and can't tell a claim
//! in plain words ("led the team") that nobody made.

use std::collections::BTreeSet;

/// The most it lists.
const MOST: usize = 12;

/// Words written with a capital that name nothing.
const PLAIN: &[&str] = &[
    "i",
    "im",
    "ive",
    "id",
    "ill",
    "dear",
    "hi",
    "hello",
    "best",
    "regards",
    "kind",
    "sincerely",
    "yours",
    "thanks",
    "thank",
    "you",
    "hiring",
    "manager",
    "team",
    "linkedin",
    "github",
    "cv",
    "resume",
    "readme",
    "re",
    "ps",
    "mr",
    "ms",
    "mrs",
    "mx",
    "dr",
    "the",
    "a",
    "an",
    "and",
    "or",
    "of",
    "my",
    "we",
    "our",
    "ok",
];

/// What in `draft` is in none of `sources`, in the order it's first said.
pub fn unsaid(draft: &str, sources: &[&str]) -> Vec<String> {
    let known: BTreeSet<String> = sources
        .iter()
        .flat_map(|s| s.split_whitespace().flat_map(parts))
        .map(|p| key(&p))
        .collect();
    let mut out: Vec<String> = vec![];
    let mut seen = BTreeSet::new();
    for line in draft.lines() {
        // A heading's capitals are its style.
        if line.trim_start().starts_with('#') {
            continue;
        }
        let mut starts = true;
        // The words of one name, as long as they follow each other.
        let mut name: Vec<String> = vec![];
        for (i, word) in line.split_whitespace().enumerate() {
            let ends = word
                .trim_end_matches(['"', '\'', ')', '”', '’', '*', '_'])
                .ends_with(['.', '!', '?', ':']);
            // The number of a list's line.
            let counts = i == 0
                && word.ends_with(['.', ')'])
                && word
                    .trim_end_matches(['.', ')'])
                    .chars()
                    .all(|c| c.is_ascii_digit());
            let bullet = !word.contains(char::is_alphanumeric);
            let link = word.contains("://") || word.contains('@');
            for p in parts(word) {
                if counts || bullet || link {
                    break;
                }
                let k = key(&p);
                let number = p.contains(|c: char| c.is_ascii_digit());
                let capital = p.chars().next().is_some_and(char::is_uppercase);
                // Inside a word it's a name wherever it stands ("PostgreSQL", "SQL").
                let inner = p.chars().skip(1).any(char::is_uppercase);
                let named = (capital && !starts || inner) && !PLAIN.contains(&k.as_str());
                if (number || named) && !known.contains(&k) {
                    name.push(p);
                } else {
                    push(&mut out, &mut seen, &mut name);
                }
                starts = false;
            }
            if ends || word.ends_with(',') || word.ends_with(';') {
                push(&mut out, &mut seen, &mut name);
            }
            starts = starts && bullet || ends || counts;
        }
        push(&mut out, &mut seen, &mut name);
    }
    if out.len() > MOST {
        let more = out.len() - MOST;
        out.truncate(MOST);
        out.push(format!("and {more} more"));
    }
    out
}

fn push(out: &mut Vec<String>, seen: &mut BTreeSet<String>, name: &mut Vec<String>) {
    let said = std::mem::take(name).join(" ");
    if !said.is_empty() && seen.insert(said.to_lowercase()) {
        out.push(said);
    }
}

/// The words in `word`, without what's round them: `(2021–2024),` is 2021 and 2024; `C++`, `40%`
/// and `1,200.50` stay whole.
fn parts(word: &str) -> Vec<String> {
    word.split([
        '/', '–', '—', '-', '(', ')', '[', ']', '|', '"', '“', '”', '*', '_', '`',
    ])
    .map(|p| {
        p.trim_matches(|c: char| {
            !c.is_alphanumeric() && !matches!(c, '+' | '#' | '%' | '$' | '€' | '£')
        })
        .trim_start_matches(['#', '+', '%'])
        .to_string()
    })
    .filter(|p| p.contains(char::is_alphanumeric))
    .collect()
}

/// How two ways of writing one thing are the same: no case, no apostrophe or its `s`, no commas
/// or currency in a number.
fn key(part: &str) -> String {
    let p = part.to_lowercase().replace('’', "'");
    let p = p.strip_suffix("'s").unwrap_or(&p);
    p.chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, '.' | '+' | '#'))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::unsaid;

    const CV: &str = "# Robin Vale\nBridge engineer at Alder & Finch, 2019–2024. Cut costs by 12%.\nSkills: AutoCAD, SQL\n";

    #[test]
    fn what_nobody_said_is_found() {
        let draft = "I'm Robin, a bridge engineer. From 2017 to 2024 I worked at Alder & Finch and then at Northwind Labs, where I cut costs by 40%. I write SQL and Rust.";
        assert_eq!(
            unsaid(draft, &[CV]),
            ["2017", "Northwind Labs", "40%", "Rust"]
        );
    }

    #[test]
    fn what_was_said_anywhere_passes() {
        let draft = "# About Me\nDear Hiring Manager,\n\n1. At Alder & Finch's bridge team (2019-2024), I used AutoCAD.\n2. Costs fell 12%.\n- Happy to move to Lisbon.\n\nBest regards,\nRobin Vale\nhttps://example.com/2031";
        assert_eq!(
            unsaid(draft, &[CV, "I can move to Lisbon in spring"]),
            Vec::<String>::new()
        );
        assert_eq!(
            unsaid("They paid $1,200.", &["1200 a month"]),
            Vec::<String>::new()
        );
    }

    #[test]
    fn a_thing_is_said_once_and_the_list_ends() {
        let many: String = (2000..2060).map(|y| format!("in {y} and ")).collect();
        let said = unsaid(&format!("{many}{many}"), &[]);
        assert_eq!(said.len(), super::MOST + 1);
        assert_eq!(said[super::MOST], "and 48 more");
        assert_eq!(unsaid("in 2001, 2001 and 2001", &[]), ["2001"]);
        assert_eq!(unsaid("", &[CV]), Vec::<String>::new());
    }
}
