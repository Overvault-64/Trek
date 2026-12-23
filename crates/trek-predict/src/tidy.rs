//! What's kept of a model's answer: the end of the word the caret is in, when the answer goes
//! on from exactly what was typed. Anything else a small model adds (a label, quotation marks,
//! the words after that one, an answer to the message instead of its end) is cut, or the answer
//! is dropped.

use crate::Request;
use crate::nearby::{WORD_REST, in_word};

/// Labels a model repeats from the prompt ahead of its answer.
const LABELS: [&str; 5] = [
    "finished message:",
    "unfinished message:",
    "message:",
    "person:",
    "user:",
];

/// The text to draw after the caret, from a model's `raw` answer to `request`: the rest of the
/// word being typed. `None` when the answer doesn't continue what's typed, or doesn't go on in
/// the same word.
pub fn suggestion(request: &Request, raw: &str) -> Option<String> {
    let line = first_line(raw)?;
    let stem = request.stem();
    // The sentence being typed, or the whole line it's on when the model repeated that.
    let line_typed = request.typed.rsplit('\n').next().unwrap_or_default().trim();
    let rest = after_prefix(line, stem.trim_end()).or_else(|| after_prefix(line, line_typed))?;
    // A space typed after the last word: no word is being typed, and none is finished.
    if stem.ends_with(char::is_whitespace) {
        return None;
    }
    let end = rest
        .char_indices()
        .find(|&(_, c)| !in_word(c))
        .map_or(rest.len(), |(i, _)| i);
    let word = rest[..end].trim_end_matches(['-', '_', '\'', '’']);
    (word.chars().count() >= WORD_REST).then(|| word.to_string())
}

/// The answer's first line of text, without a reasoning model's thinking, a repeated label or
/// quotation marks around it.
fn first_line(raw: &str) -> Option<&str> {
    let mut text = raw;
    // `<think>…</think>` ahead of the answer (a local reasoning model).
    while let Some(start) = text.find("<think>") {
        let Some(end) = text[start..].find("</think>") else {
            return None;
        };
        if !text[..start].trim().is_empty() {
            break;
        }
        text = &text[start + end + "</think>".len()..];
    }
    let mut line = text.lines().map(str::trim).find(|l| !l.is_empty())?;
    loop {
        let lower = line.to_lowercase();
        match LABELS.iter().find(|label| lower.starts_with(**label)) {
            // Labels are ASCII, so the same number of bytes in `line`.
            Some(label) => line = line[label.len()..].trim_start(),
            None => break,
        }
    }
    for (open, close) in [('"', '"'), ('\'', '\''), ('“', '”'), ('`', '`')] {
        if line.len() >= open.len_utf8() + close.len_utf8()
            && line.starts_with(open)
            && line.ends_with(close)
        {
            let inner = &line[open.len_utf8()..line.len() - close.len_utf8()];
            // Marks around the whole answer, not a quotation that starts and one that ends it.
            if !inner.contains([open, close]) {
                line = inner.trim();
            }
        }
    }
    (!line.is_empty()).then_some(line)
}

/// What follows `prefix` in `line`, when `line` starts with it: letter for letter, though a
/// model may change a letter's case or the spaces between words on the way.
fn after_prefix<'a>(line: &'a str, prefix: &str) -> Option<&'a str> {
    if let Some(rest) = line.strip_prefix(prefix) {
        return Some(rest);
    }
    let mut have = line.char_indices().peekable();
    let mut want = prefix.chars().peekable();
    while let Some(&w) = want.peek() {
        let &(_, c) = have.peek()?;
        if w.is_whitespace() {
            if !c.is_whitespace() {
                return None;
            }
            while want.next_if(|w| w.is_whitespace()).is_some() {}
            while have.next_if(|(_, c)| c.is_whitespace()).is_some() {}
        } else {
            if !w.to_lowercase().eq(c.to_lowercase()) {
                return None;
            }
            want.next();
            have.next();
        }
    }
    let at = have.peek().map_or(line.len(), |&(i, _)| i);
    Some(&line[at..])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(text: &str) -> Request {
        Request {
            turns: vec![],
            typed: text.into(),
        }
    }

    #[test]
    fn a_completion_is_the_end_of_the_word_being_typed() {
        let s = |text: &str, raw: &str| suggestion(&typed(text), raw);
        assert_eq!(
            s("make them more abs", "make them more abstract shapes"),
            Some("tract".into())
        );
        // A capital or a doubled space changed on the way still lines up.
        assert_eq!(
            s("Why does  the bui", "why does the build fail on Windows?"),
            Some("ld".into())
        );
        // Only the sentence being typed is matched, whether or not the model repeats what was
        // typed before it.
        assert_eq!(
            s(
                "That works. Now can you also wri",
                "Now can you also write a test?"
            ),
            Some("te".into())
        );
        assert_eq!(
            s(
                "That works. Now can you also wri",
                "That works. Now can you also write a test?"
            ),
            Some("te".into())
        );
        // A word of a name or a path keeps its joins; the marks after it go.
        assert_eq!(
            s("rename it to offl", "rename it to offline_banner, please"),
            Some("ine_banner".into())
        );
        assert_eq!(
            s("is it the user", "is it the user's fault?"),
            Some("'s".into())
        );
        // Letters beyond ASCII keep their bytes.
        assert_eq!(
            s("kannst du die Prüf", "Kannst du die Prüfung wiederholen?"),
            Some("ung".into())
        );
    }

    #[test]
    fn an_answer_that_does_not_finish_the_word_is_dropped() {
        let s = |text: &str, raw: &str| suggestion(&typed(text), raw);
        // The model answered the message, or rewrote it.
        assert_eq!(
            s("can you show me more opt", "Here are four more options."),
            None
        );
        assert_eq!(
            s("can you show me more opt", "could you show more options?"),
            None
        );
        // The word was whole: the model went on to the next one.
        assert_eq!(
            s("write a function that", "write a function that sorts"),
            None
        );
        // One letter more isn't worth showing.
        assert_eq!(s("run the test", "run the tests"), None);
        // Nothing added, or less than what's typed.
        assert_eq!(s("write a funct", "write a funct"), None);
        assert_eq!(s("write a funct", ""), None);
        assert_eq!(s("write a funct", "write a"), None);
        // After a space no word is being typed: nothing is kept, whatever came back.
        assert_eq!(s("write a ", "write a function"), None);
    }

    #[test]
    fn labels_quotes_and_thinking_are_cut() {
        let s = |text: &str, raw: &str| suggestion(&typed(text), raw);
        assert_eq!(
            s(
                "no, first run the whole sui",
                "Finished message: \"no, first run the whole suite on a slow runner.\"\nThat should give us a clearer picture."
            ),
            Some("te".into())
        );
        assert_eq!(
            s(
                "no, first run the whole sui",
                "<think>\nthe user wants tests\n</think>\n\nno, first run the whole suite. Then push it."
            ),
            Some("te".into())
        );
        // Thinking that never ended is no answer.
        assert_eq!(s("no, first run the whole sui", "<think>hmm"), None);
        assert_eq!(
            s("I like the fou", "“I like the fourth option.”"),
            Some("rth".into())
        );
    }
}
