//! What's kept of a model's answer: one line, in the user's voice, that continues exactly what
//! they typed. Anything else a small model adds (a label, quotation marks, a second paragraph,
//! an answer to the message instead of its end) is cut or the answer is dropped.

use crate::Request;

/// The longest text drawn after the caret: a whole next message, and the end of a sentence.
const NEXT_MAX: usize = 240;
const FINISH_MAX: usize = 120;

/// Labels a model repeats from the prompt ahead of its answer.
const LABELS: [&str; 7] = [
    "finished message:",
    "the person's next message:",
    "next message:",
    "unfinished message:",
    "message:",
    "person:",
    "user:",
];

/// How an assistant starts a reply; the user's next message never starts so.
const NOT_THE_USER: [&str; 8] = [
    "i'm sorry",
    "i am sorry",
    "i cannot",
    "i can't",
    "as an ai",
    "sure,",
    "sure!",
    "certainly",
];

/// The text to draw after the caret, from a model's `raw` answer to `request`. `None` when the
/// answer isn't a continuation of what's typed, or is nothing the user would send.
pub fn suggestion(request: &Request, raw: &str) -> Option<String> {
    let line = first_line(raw)?;
    let text = if request.wants_next() {
        let lower = line.to_lowercase().replace('’', "'");
        if NOT_THE_USER.iter().any(|start| lower.starts_with(start)) {
            return None;
        }
        cut(line, NEXT_MAX)
    } else {
        let stem = request.stem();
        // The sentence being typed, or the whole line it's on when the model repeated that.
        let line_typed = request.typed.rsplit('\n').next().unwrap_or_default().trim();
        let rest =
            after_prefix(line, stem.trim_end()).or_else(|| after_prefix(line, line_typed))?;
        // A space is already typed after the last word: the rest starts at its next word.
        let rest = if stem.ends_with(char::is_whitespace) {
            rest.trim_start()
        } else {
            rest
        };
        cut(one_sentence(rest), FINISH_MAX)
    };
    let text = text.trim_end();
    // A redaction's mark in an answer is the model quoting the prompt back, not a message.
    if text.trim().is_empty() || text.contains("[redacted") || text.contains(" hidden]") {
        return None;
    }
    Some(text.to_string())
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

/// `text` up to the end of its first sentence: a completion finishes one, and never starts the
/// next.
fn one_sentence(text: &str) -> &str {
    for (i, c) in text.char_indices() {
        let after = i + c.len_utf8();
        if matches!(c, '.' | '?' | '!')
            && text[after..].starts_with(char::is_whitespace)
            && !text[after..].trim().is_empty()
        {
            return &text[..after];
        }
    }
    text
}

/// `text` in at most `max` characters, ending at a word's end.
fn cut(text: &str, max: usize) -> &str {
    let Some((end, _)) = text.char_indices().nth(max) else {
        return text;
    };
    let kept = &text[..end];
    match kept.rfind(char::is_whitespace) {
        Some(space) if space > 0 => kept[..space].trim_end(),
        _ => kept,
    }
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

    fn next() -> Request {
        Request::default()
    }

    #[test]
    fn a_completion_is_what_follows_the_typed_text() {
        let s = |text: &str, raw: &str| suggestion(&typed(text), raw);
        assert_eq!(
            s(
                "yes, and also add",
                "yes, and also add a timeout for the redirect check."
            ),
            Some(" a timeout for the redirect check.".into())
        );
        // A space already typed isn't drawn twice.
        assert_eq!(
            s("yes, and also add ", "yes, and also add a timeout."),
            Some("a timeout.".into())
        );
        // Mid-word: the rest of the word, with no space.
        assert_eq!(
            s("make them more abs", "make them more abstract"),
            Some("tract".into())
        );
        // A capital or a doubled space changed on the way still lines up.
        assert_eq!(
            s("Why does  the bui", "why does the build fail on Windows?"),
            Some("ld fail on Windows?".into())
        );
        // Only the sentence being typed is matched, whether or not the model repeats what was
        // typed before it.
        assert_eq!(
            s(
                "That works. Now can you also",
                "Now can you also add a test?"
            ),
            Some(" add a test?".into())
        );
        assert_eq!(
            s(
                "That works. Now can you also",
                "That works. Now can you also add a test?"
            ),
            Some(" add a test?".into())
        );
        // Quotation marks inside an answer are its own.
        assert_eq!(
            s("rename the", "rename the \"foo\" field to \"bar\""),
            Some(" \"foo\" field to \"bar\"".into())
        );
        assert_eq!(
            suggestion(&next(), "\"foo\" should become \"bar\""),
            Some("\"foo\" should become \"bar\"".into())
        );
        // Letters beyond ASCII keep their bytes.
        assert_eq!(
            s("kannst du die Prüf", "Kannst du die Prüfung wiederholen?"),
            Some("ung wiederholen?".into())
        );
    }

    #[test]
    fn an_answer_that_does_not_continue_the_typed_text_is_dropped() {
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
        // Nothing added.
        assert_eq!(s("write a function that", "write a function that"), None);
        assert_eq!(s("write a function that", "write a function that  "), None);
        assert_eq!(s("write a function that", ""), None);
        // Shorter than what's typed.
        assert_eq!(s("write a function that", "write a"), None);
    }

    #[test]
    fn labels_quotes_thinking_and_second_thoughts_are_cut() {
        let s = |text: &str, raw: &str| suggestion(&typed(text), raw);
        assert_eq!(
            s(
                "no, first run the whole",
                "Finished message: \"no, first run the whole suite on a slow runner.\"\nThat should give us a clearer picture."
            ),
            Some(" suite on a slow runner.".into())
        );
        assert_eq!(
            s(
                "no, first run the whole",
                "<think>\nthe user wants tests\n</think>\n\nno, first run the whole suite. Then push it."
            ),
            Some(" suite.".into())
        );
        // Thinking that never ended is no answer.
        assert_eq!(s("no, first run the whole", "<think>hmm"), None);
        assert_eq!(
            suggestion(
                &next(),
                "User: yes please push and open a pull request\n\nOK!"
            ),
            Some("yes please push and open a pull request".into())
        );
        assert_eq!(
            suggestion(&next(), "“I like the fourth option.”"),
            Some("I like the fourth option.".into())
        );
    }

    #[test]
    fn a_next_message_is_one_the_user_would_send() {
        for raw in [
            "I'm sorry, I can't help with that.",
            "Sure, here are more options:",
            "As an AI model I cannot",
            "   \n  ",
            "use [redacted] for the key",
            "it printed [DEPLOY_PIN hidden] again",
        ] {
            assert_eq!(suggestion(&next(), raw), None, "{raw:?}");
        }
        assert_eq!(
            suggestion(&next(), "yes, push it"),
            Some("yes, push it".into())
        );
    }

    #[test]
    fn long_answers_end_at_a_word() {
        let long = "more words ".repeat(60);
        let next = suggestion(&next(), &long).expect("kept");
        assert!(next.chars().count() <= NEXT_MAX);
        assert!(
            next.ends_with("words") || next.ends_with("more"),
            "{next:?}"
        );
        let raw = format!("write a function that {long}");
        let rest = suggestion(&typed("write a function that"), &raw).expect("kept");
        assert!(rest.chars().count() <= FINISH_MAX);
        assert!(rest.starts_with(" more words"));
        assert!(!rest.ends_with(' '));
    }
}
