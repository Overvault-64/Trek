//! What a model is asked: the thread's newest messages, cut to what a small model takes and
//! with everything Trek redacts taken out, then the sentence being typed, to finish the word the
//! caret is in. Only that word is kept of the answer (`tidy`): replayed over real messages, a
//! small model finishing a word was right about six times in seven, and its guesses at the words
//! after one, or at a whole next message, hardly ever.

/// One message of the thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Turn {
    /// The user's (else the agent's answer).
    pub user: bool,
    pub text: String,
}

/// What a prediction is made from.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Request {
    /// The thread's messages, oldest first. Only the newest few are read.
    pub turns: Vec<Turn>,
    /// What's typed so far, up to the caret.
    pub typed: String,
}

/// A request as a model gets it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    pub instructions: String,
    pub prompt: String,
    /// The most the model may write: what's typed of the sentence, which it repeats, and a few
    /// words more. A long answer is slow.
    pub max_tokens: u32,
}

/// How many of the newest messages are read, and how much of them in all (characters; about
/// four to a token, so well inside the 4,096 tokens Apple's on-device model holds).
const TURNS: usize = 6;
const BUDGET: usize = 3_600;
/// How much of one message is kept: its start and its end, as a question is usually asked last.
const USER_KEEPS: (usize, usize) = (350, 150);
const AGENT_KEEPS: (usize, usize) = (250, 650);
/// How much of the message being typed is read besides its last sentence.
const BEFORE: usize = 400;
/// The longest sentence that's finished for the user: past it they aren't pausing for a word.
const MAX_STEM: usize = 300;

const FINISH: &str = "You are the autocomplete of a chat box. A person is typing a message to their coding assistant and has stopped mid-sentence. Reply with the finished message on one line: repeat the unfinished message exactly as typed, then add the few words that finish the sentence the way this person would, in the language they write in. Never answer the message, never add a second sentence, no quotation marks.\n\nExample\nUnfinished message: can you also add a\nFinished message: can you also add a test for the empty case?\n\nExample\nUnfinished message: why does the bui\nFinished message: why does the build fail on Windows?";

impl Request {
    /// Where the sentence being typed starts in `typed`: after the last line break, and after
    /// the last sentence that ended (`.`, `?` or `!` with a space after it).
    fn stem_start(&self) -> usize {
        let line = self.typed.rfind('\n').map_or(0, |i| i + 1);
        let mut start = line;
        for (i, c) in self.typed[line..].char_indices() {
            let after = line + i + c.len_utf8();
            if matches!(c, '.' | '?' | '!') && self.typed[after..].starts_with(char::is_whitespace)
            {
                start = after;
            }
        }
        let rest = &self.typed[start..];
        start + (rest.len() - rest.trim_start().len())
    }

    /// The sentence being typed, as far as it goes (trailing space included).
    pub(crate) fn stem(&self) -> &str {
        &self.typed[self.stem_start()..]
    }

    /// What was typed before that sentence, its newest part.
    fn before(&self) -> String {
        let before = self.typed[..self.stem_start()].trim();
        let before = before.split_whitespace().collect::<Vec<_>>().join(" ");
        tail_words(&before, BEFORE)
    }
}

/// What to ask a model for `request`. `None` unless the caret is in a word (three letters of it
/// typed or more) of a sentence to finish: not for an empty prompt, the space after a word, a
/// command, too little, too much, or text with a secret in it.
pub fn ask(request: &Request) -> Option<Asked> {
    let context = conversation(&request.turns);
    let stem = request.stem().trim_end();
    let words = stem.split_whitespace().count();
    // With a conversation behind it a first word is enough to go on; without one, two.
    let enough = stem.chars().count() >= 3 && (words >= 2 || !context.is_empty());
    if !enough
        || stem.len() > MAX_STEM
        || request.typed.trim_start().starts_with('/')
        || stem.ends_with(['.', '?', '!', ':', ';'])
        || crate::nearby::word_typed(&request.typed)
            .is_none_or(|(_, word)| word.chars().count() < crate::nearby::WORD_TYPED)
    {
        return None;
    }
    // Something Trek redacts is in what's typed: that goes to no model, and a sentence with a
    // hole in it can't be finished.
    if redact(&request.typed) != request.typed {
        return None;
    }
    let before = request.before();
    let before = if before.is_empty() {
        String::new()
    } else {
        format!("Earlier in the same message: {before}\n\n")
    };
    Some(Asked {
        instructions: FINISH.into(),
        prompt: format!("{context}{before}Unfinished message: {stem}\nFinished message:"),
        // It repeats the sentence first, then the word's end: about four bytes a token in English,
        // and at most a token a character in a script of three-byte letters.
        max_tokens: (stem.len() / 3 + 12) as u32,
    })
}

/// `text` without the secrets agents were given (by value) and anything shaped like a key, a
/// token or a password: what Trek takes out of a crash report or a feedback log.
pub fn redact(text: &str) -> String {
    let known = trek_core::session_secrets::known();
    let text = trek_core::session_secrets::scrub(text, &known);
    trek_core::scrub::redact_secrets(&text)
}

/// The newest messages as a transcript, oldest first, or nothing when there are none.
fn conversation(turns: &[Turn]) -> String {
    let mut kept: Vec<String> = Vec::new();
    let mut used = 0;
    for turn in turns.iter().rev() {
        if kept.len() == TURNS {
            break;
        }
        let keeps = if turn.user { USER_KEEPS } else { AGENT_KEEPS };
        let text = clip(&turn.text, keeps);
        if text.is_empty() {
            continue;
        }
        let size = text.chars().count();
        // The newest message always goes in; an older one only if it fits.
        if !kept.is_empty() && used + size > BUDGET {
            break;
        }
        used += size;
        let who = if turn.user { "Person" } else { "Assistant" };
        kept.push(format!("{who}: {text}"));
    }
    if kept.is_empty() {
        return String::new();
    }
    kept.reverse();
    format!(
        "The conversation so far, for context:\n\n{}\n\n",
        kept.join("\n\n")
    )
}

/// One message for the transcript: redacted whole (before any cut, so half a key is never left
/// behind), its code blocks named rather than quoted, on one line, its middle left out when long.
fn clip(text: &str, (head, tail): (usize, usize)) -> String {
    let text = redact(text);
    let mut prose = String::new();
    let mut in_code = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            if !in_code {
                prose.push_str(" [code] ");
            }
            in_code = !in_code;
        } else if !in_code {
            prose.push_str(line);
            prose.push(' ');
        }
    }
    let prose = prose.split_whitespace().collect::<Vec<_>>().join(" ");
    let count = prose.chars().count();
    if count <= head + tail {
        return prose;
    }
    let start: String = prose.chars().take(head).collect();
    let end: String = prose.chars().skip(count - tail).collect();
    format!("{start} … {end}")
}

/// The last `max` characters of `text`, from a word's start.
fn tail_words(text: &str, max: usize) -> String {
    let count = text.chars().count();
    if count <= max {
        return text.to_string();
    }
    let tail: String = text.chars().skip(count - max).collect();
    match tail.split_once(char::is_whitespace) {
        Some((_, rest)) => rest.trim_start().to_string(),
        None => tail,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(text: &str) -> Turn {
        Turn {
            user: true,
            text: text.into(),
        }
    }

    fn agent(text: &str) -> Turn {
        Turn {
            user: false,
            text: text.into(),
        }
    }

    fn typed(turns: Vec<Turn>, typed: &str) -> Request {
        Request {
            turns,
            typed: typed.into(),
        }
    }

    #[test]
    fn nothing_is_asked_for_an_empty_prompt_or_after_a_word() {
        let convo = || vec![user("fix the login test"), agent("Done. Shall I push it?")];
        assert_eq!(ask(&Request::default()), None);
        assert_eq!(ask(&typed(convo(), "")), None);
        assert_eq!(ask(&typed(convo(), "  ")), None);
        // A word typed and the space after it: what comes next is anyone's guess.
        assert_eq!(ask(&typed(convo(), "yes and run the ")), None);
        // In a word: its end is asked for.
        assert!(
            ask(&typed(convo(), "yes and run the te")).is_none(),
            "two letters"
        );
        let asked = ask(&typed(convo(), "yes and run the tes")).expect("asked");
        assert_eq!(
            asked.prompt,
            "The conversation so far, for context:\n\nPerson: fix the login test\n\nAssistant: Done. Shall I push it?\n\nUnfinished message: yes and run the tes\nFinished message:"
        );
        // Room for the sentence repeated and the word's end.
        assert_eq!(asked.max_tokens, 18);
    }

    #[test]
    fn typing_asks_for_the_sentence_to_be_finished() {
        let asked = ask(&typed(vec![], "write a function that")).expect("asked");
        assert!(asked.instructions.starts_with("You are the autocomplete"));
        assert_eq!(
            asked.prompt,
            "Unfinished message: write a function that\nFinished message:"
        );
        // Only the sentence being typed is to be finished; the rest of the message is context.
        let asked = ask(&typed(
            vec![user("fix it"), agent("Fixed.")],
            "That works.\nThanks! Now can you also wri",
        ))
        .expect("asked");
        assert!(asked.prompt.ends_with(
            "Earlier in the same message: That works. Thanks!\n\nUnfinished message: Now can you also wri\nFinished message:"
        ));
    }

    #[test]
    fn what_is_not_a_sentence_to_finish_asks_nothing() {
        let convo = || vec![user("fix it"), agent("Fixed.")];
        for text in [
            "/imp",
            "/model opus and then",
            "ok",
            "That works.",
            "Is it done?",
            "Thanks! ",
            "do these:",
        ] {
            assert_eq!(ask(&typed(convo(), text)), None, "{text:?}");
        }
        // One word is too little with no conversation to read it against, and enough with one.
        assert_eq!(ask(&typed(vec![], "write")), None);
        assert_eq!(ask(&typed(convo(), "wr")), None);
        assert!(ask(&typed(convo(), "write")).is_some());
        // A sentence that long isn't waiting for a word.
        let long = "word ".repeat(80);
        assert_eq!(ask(&typed(convo(), &long)), None);
    }

    #[test]
    fn secrets_never_reach_a_model() {
        // Built at run time: nothing shaped like a real key is written in this file.
        let key = format!("sk-{}", "a1b2c3d4e5".repeat(3));
        let password = format!("PASSWORD={}", "hunter2".repeat(2));
        let asked = ask(&typed(
            vec![
                user(&format!("my key is {key}, use it")),
                agent(&format!("Set. {password} is in .env too. Anything else?")),
            ],
            "now dep",
        ))
        .expect("asked");
        assert!(!asked.prompt.contains(&key), "{}", asked.prompt);
        assert!(!asked.prompt.contains("hunter2"), "{}", asked.prompt);
        assert!(asked.prompt.contains("my key is [redacted], use it"));
        // Typed with a secret in it: nothing is asked at all.
        assert_eq!(
            ask(&typed(vec![], &format!("use the key {key} and then"))),
            None
        );
        // A value an agent was given goes by its value, whatever its shape.
        trek_core::session_secrets::remember("DEPLOY_PIN", "pineapple-4471");
        let asked = ask(&typed(
            vec![user("deploy"), agent("Deployed with pineapple-4471. Next?")],
            "and check",
        ))
        .expect("asked");
        assert!(!asked.prompt.contains("pineapple-4471"), "{}", asked.prompt);
    }

    #[test]
    fn a_long_thread_is_cut_to_its_newest_part() {
        let mut turns = Vec::new();
        for i in 0..20 {
            turns.push(user(&format!("question {i}")));
            turns.push(agent(&format!("answer {i}")));
        }
        let asked = ask(&typed(turns, "and wri")).expect("asked");
        assert!(asked.prompt.contains("answer 19"));
        assert!(asked.prompt.contains("question 17"));
        assert!(!asked.prompt.contains("answer 16"), "{}", asked.prompt);

        // A long answer keeps its start and its end, and its code is named, not quoted.
        let long = format!(
            "Start of it. {}\n```rust\nfn secret_sauce() {{}}\n```\n{} Which one do you want?",
            "middle ".repeat(300),
            "more ".repeat(100)
        );
        let asked = ask(&typed(vec![user("go"), agent(&long)], "the fir")).expect("asked");
        assert!(asked.prompt.contains("Assistant: Start of it."));
        assert!(asked.prompt.contains(" … "));
        assert!(asked.prompt.contains("Which one do you want?"));
        assert!(!asked.prompt.contains("secret_sauce"));
        assert!(
            asked.prompt.chars().count() < 1_200,
            "{}",
            asked.prompt.len()
        );

        // Everything asked stays inside the budget, however long the messages.
        let turns = (0..12)
            .map(|i| Turn {
                user: i % 2 == 0,
                text: "lorem ipsum ".repeat(500),
            })
            .collect();
        let asked = ask(&typed(turns, "lor")).expect("asked");
        assert!(asked.prompt.chars().count() < BUDGET + 1_200);
    }
}
