//! What the conversation itself says about the next words: the end of a word being typed, when
//! only one word in the conversation starts that way, or a name, a path or a command that followed
//! the last few words typed, where the conversation has them in that order. No model is asked, and
//! nothing is guessed: replayed over real messages, a word's end was right about six times in
//! seven, where a small model's guess at the rest of a sentence was hardly ever right in full.
//! Any words that followed the last three were right only about six times in ten, so after a
//! space it takes four, and something a person types again as it's written (`as_written`).

use crate::{Request, redact};

/// How many of the newest messages are read.
const TURNS: usize = 6;
/// Letters of a word typed before its end is offered (fewer fit too many words), and the fewest
/// letters worth offering.
pub(crate) const WORD_TYPED: usize = 3;
pub(crate) const WORD_REST: usize = 2;
/// Words just typed that the conversation must have in the same order before what followed them
/// there is offered, and the most words offered.
const PHRASE_KEY: usize = 4;
const PHRASE_MAX: usize = 3;
/// What's around a word but no part of it, for telling words apart.
const AROUND: &[char] = &[
    '"', '\'', '`', '.', ',', ';', ':', '!', '?', '(', ')', '[', ']', '{', '}', '…', '“', '”', '‘',
    '’', '*',
];

/// The text to draw after the caret for `request` from the conversation's own words, or `None`
/// when they don't settle it.
pub fn from_conversation(request: &Request) -> Option<String> {
    let typed = request.typed.as_str();
    // Nothing typed, a command, or a secret typed in it (nothing is offered around one).
    if typed.trim().is_empty() || typed.trim_start().starts_with('/') || redact(typed) != typed {
        return None;
    }
    // Redacted first, so a secret is never offered back, whole or in part, and its mark is no
    // words to offer either.
    let texts: Vec<String> = request
        .turns
        .iter()
        .rev()
        .take(TURNS)
        .map(|turn| unmarked(&redact(&turn.text)))
        .collect();
    if typed.ends_with(char::is_whitespace) {
        phrase(&texts, typed)
    } else {
        word_end(&texts, typed)
    }
}

/// `text` with what redaction put in place of a secret (`[redacted]`, `[NAME hidden]`) made a
/// break between sentences: no word of it is offered, and no phrase runs across it.
fn unmarked(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        let Some(close) = rest[open..].find(']') else {
            break;
        };
        let inner = &rest[open + 1..open + close];
        out.push_str(&rest[..open]);
        if inner.starts_with("redacted") || inner.ends_with(" hidden") {
            out.push_str(" . ");
        } else {
            out.push_str(&rest[open..=open + close]);
        }
        rest = &rest[open + close + 1..];
    }
    out.push_str(rest);
    out
}

/// The word being typed at the end of `typed` (from a letter on), and where it starts.
pub(crate) fn word_typed(typed: &str) -> Option<(usize, &str)> {
    let start = typed
        .char_indices()
        .rev()
        .take_while(|&(_, c)| in_word(c))
        .last()
        .map(|(i, _)| i)?;
    let word = &typed[start..];
    // From its first letter: a number, a dash or a quote ahead of it is no part of the word.
    let letter = word.find(char::is_alphabetic)?;
    Some((start + letter, &word[letter..]))
}

pub(crate) fn in_word(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '\'' | '’')
}

/// The words of `text`: runs of letters, digits, `_`, `-` and apostrophes, from a letter to a
/// letter or digit.
fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !in_word(c)).filter_map(|run| {
        let start = run.find(char::is_alphabetic)?;
        let run = &run[start..];
        let end = run
            .char_indices()
            .rev()
            .find(|(_, c)| c.is_alphanumeric())
            .map(|(i, c)| i + c.len_utf8())?;
        Some(&run[..end])
    })
}

/// The end of the word being typed, when exactly one word of the conversation (or of what's
/// typed before it) starts with it. One that is just what's typed counts too: the word may be
/// finished already.
fn word_end(texts: &[String], typed: &str) -> Option<String> {
    let (start, part) = word_typed(typed)?;
    if part.chars().count() < WORD_TYPED {
        return None;
    }
    let lower = part.to_lowercase();
    let earlier = &typed[..start];
    let mut found: Option<&str> = None;
    // The end of the word as the conversation writes it, where it starts letter for letter as
    // it's typed.
    let mut as_said: Option<&str> = None;
    for word in texts
        .iter()
        .flat_map(|text| words(text))
        .chain(words(earlier))
    {
        let word_lower = word.to_lowercase();
        if !word_lower.starts_with(&lower) {
            continue;
        }
        match found {
            Some(seen) if seen.to_lowercase() != word_lower => return None,
            Some(_) => {}
            None => found = Some(word),
        }
        if let Some(rest) = word.strip_prefix(part) {
            match as_said {
                // "fetchProfile" and "fetchprofile" were both said: no telling which.
                Some(seen) if seen != rest => return None,
                Some(_) => {}
                None => as_said = Some(rest),
            }
        }
    }
    let word = found?;
    let rest = match as_said {
        // "fet" goes on to "fetchProfile" with its capital: a name is only right as it's written.
        Some(rest) => rest.to_string(),
        None => {
            let rest: String = word.chars().skip(part.chars().count()).collect();
            // Typed in lower case where the conversation has a capital, it goes on in lower case
            // ("git" + "hub", not "Hub").
            // All in capitals, it stays in capitals ("OFFL" + "INE").
            if part.chars().all(|c| !c.is_lowercase()) {
                rest.to_uppercase()
            } else if part.chars().any(char::is_uppercase) {
                rest
            } else {
                rest.to_lowercase()
            }
        }
    };
    (rest.chars().count() >= WORD_REST).then_some(rest)
}

/// A word as it's compared: lower case, without the marks around it.
fn plain(word: &str) -> String {
    word.trim_matches(AROUND).to_lowercase()
}

/// Whether a sentence (or the part of one ahead of a colon) ends with `word`, whatever closes
/// around it ("done.", "done.)", "**done.**").
fn ends_sentence(word: &str) -> bool {
    word.trim_end_matches(['"', '\'', '`', ')', ']', '}', '”', '’', '*'])
        .ends_with(['.', '?', '!', ';', ':', '…'])
}

/// Whether `word` is one that's typed again as it's written: a name, a path, a command's flag or
/// a code word, by its own letters (`_`, `/`, `.`, `-`, a digit, a capital inside) or its
/// backticks. What follows in plain words is anybody's guess.
fn as_written(word: &str) -> bool {
    let inner = word.trim_matches(AROUND);
    word.contains('`')
        || inner
            .chars()
            .any(|c| matches!(c, '_' | '/' | '.' | '-') || c.is_numeric())
        || inner.chars().skip(1).any(char::is_uppercase)
}

/// What a phrase never runs across: the end of a line, and of a table's cell.
const BREAKS: [char; 3] = ['\n', '\r', '|'];

/// What followed the last few words typed where the conversation has them in that order (or
/// what's typed before them does), when that's the same everywhere it does and it starts with a
/// name, a path or a command (`as_written`). All of it within a line, on both sides: a list item,
/// a heading, a table's cell or a new paragraph is another phrase. Nothing after a sentence
/// that's finished.
fn phrase(texts: &[String], typed: &str) -> Option<String> {
    // Each of `BREAKS` is one byte.
    let line = typed.rfind(BREAKS).map_or(0, |i| i + 1);
    let typed_words: Vec<&str> = typed[line..].split_whitespace().collect();
    if typed_words.len() < PHRASE_KEY {
        return None;
    }
    let (earlier, key) = typed_words.split_at(typed_words.len() - PHRASE_KEY);
    if key.iter().any(|w| ends_sentence(w)) {
        return None;
    }
    let key: Vec<String> = key.iter().map(|w| plain(w)).collect();
    if key.iter().any(String::is_empty) {
        return None;
    }
    let mut found: Option<(String, Vec<&str>)> = None;
    for said in texts
        .iter()
        .flat_map(|text| text.split(BREAKS))
        .chain(typed[..line].split(BREAKS))
        .map(|line| line.split_whitespace().collect::<Vec<_>>())
        .chain(std::iter::once(earlier.to_vec()))
    {
        if !follow(&said, &key, &mut found) {
            return None;
        }
    }
    let (_, next) = found?;
    if !next.first().is_some_and(|word| as_written(word)) {
        return None;
    }
    let next = paired(&next);
    let next = next.trim_end_matches(['.', ',', ';', ':', '!', '?', '…', '-']);
    (!next.is_empty() && next.chars().any(char::is_alphanumeric)).then(|| next.to_string())
}

/// `words` in a row, with the marks around them (quotes, brackets, code, bold) only where both
/// the one that opens and the one that closes are there: "`offline_banner`", but "git push" where
/// the code goes on after those words.
fn paired(words: &[&str]) -> String {
    let text = words.join(" ");
    // Byte ranges of the marks at the ends of each word. The same mark opens and closes there
    // (a quote, a backtick, an asterisk); inside a word it's part of it ("don't", "2*3").
    let mut open: Vec<(char, usize)> = Vec::new();
    let mut alone: Vec<usize> = Vec::new();
    let mut at = 0;
    for (n, word) in words.iter().enumerate() {
        let head = word.len() - word.trim_start_matches(AROUND).len();
        let tail = word.trim_end_matches(AROUND).len();
        for (i, c) in word.char_indices() {
            let i_text = at + i;
            let closes = match c {
                '(' | '[' | '{' | '“' | '‘' => {
                    open.push((c, i_text));
                    continue;
                }
                ')' => '(',
                ']' => '[',
                '}' => '{',
                '”' => '“',
                '’' if i >= tail => '‘',
                '"' | '\'' | '`' | '*' if i < head => {
                    open.push((c, i_text));
                    continue;
                }
                '"' | '\'' | '`' | '*' if i >= tail => c,
                _ => continue,
            };
            match open.iter().rposition(|&(o, _)| o == closes) {
                Some(which) => {
                    open.remove(which);
                }
                // "the users' settings": an apostrophe, and part of the word unless it's last.
                None if matches!(c, '\'' | '’') && n + 1 < words.len() => {}
                None => alone.push(i_text),
            }
        }
        at += word.len() + 1;
    }
    alone.extend(open.into_iter().map(|(_, i)| i));
    text.char_indices()
        .filter(|(i, _)| !alone.contains(i))
        .map(|(_, c)| c)
        .collect()
}

/// Where `said` (a line) has `key`'s words in a row, within a sentence, the words after them (to
/// the sentence's end, at most `PHRASE_MAX`) into `found`. False when they differ from what's
/// there.
fn follow<'a>(
    said: &[&'a str],
    key: &[String],
    found: &mut Option<(String, Vec<&'a str>)>,
) -> bool {
    for at in 0..said.len().saturating_sub(key.len()) {
        let window = &said[at..at + key.len()];
        // The sentence ends inside the words matched: what follows is another sentence's.
        if window.iter().any(|w| ends_sentence(w))
            || window.iter().map(|w| plain(w)).ne(key.iter().cloned())
        {
            continue;
        }
        let mut next = Vec::new();
        for word in &said[at + key.len()..] {
            if plain(word).is_empty() {
                break;
            }
            next.push(*word);
            if next.len() == PHRASE_MAX || ends_sentence(word) || word.ends_with(',') {
                break;
            }
        }
        if next.is_empty() {
            continue;
        }
        let plain_next = next.iter().map(|w| plain(w)).collect::<Vec<_>>().join(" ");
        match found {
            Some((seen, _)) if *seen != plain_next => return false,
            Some(_) => {}
            None => *found = Some((plain_next, next)),
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Turn;

    fn said(turns: &[(&str, bool)], typed: &str) -> Option<String> {
        from_conversation(&Request {
            turns: turns
                .iter()
                .map(|(text, user)| Turn {
                    user: *user,
                    text: text.to_string(),
                })
                .collect(),
            typed: typed.into(),
        })
    }

    const ANSWER: &str = "I moved the retry into fetch_profile and renamed the flag to \
        offline_banner. The sidebar badge now shows while a draft is waiting.";

    #[test]
    fn a_word_is_finished_when_one_word_of_the_conversation_starts_so() {
        let convo = [("can you look at the sidebar", true), (ANSWER, false)];
        assert_eq!(said(&convo, "and the offl").as_deref(), Some("ine_banner"));
        assert_eq!(said(&convo, "where is fetch_pro").as_deref(), Some("file"));
        // Typed with a capital, the word goes on as the conversation writes it.
        assert_eq!(said(&convo, "Sideb").as_deref(), Some("ar"));
        // Two words start so ("draft", "drawer" said earlier in the message): no guess.
        assert_eq!(said(&convo, "the drawer and the dra"), None);
        // The word typed may be whole already: "flag" was said, and so was "flagged".
        assert_eq!(
            said(&[("the flag is flagged", false)], "set the flag"),
            None
        );
        // Too little typed to tell, too little left to be worth it, or no such word.
        assert_eq!(said(&convo, "the of"), None);
        assert_eq!(said(&convo, "the badg"), None);
        assert_eq!(said(&convo, "the zebr"), None);
    }

    #[test]
    fn a_name_keeps_the_letters_the_conversation_wrote() {
        let one = |text, typed| said(&[(text, false)], typed);
        let code = "I moved fetchProfile into a useEffect";
        assert_eq!(one(code, "where is fet").as_deref(), Some("chProfile"));
        assert_eq!(one(code, "drop the use").as_deref(), Some("Effect"));
        // Typed in lower case where the conversation has a capital: lower case all the way.
        assert_eq!(
            one("It's on GitHub", "is it on git").as_deref(),
            Some("hub")
        );
        assert_eq!(one("Sidebar first", "the sideb").as_deref(), Some("ar"));
        // A type and a function named alike: the one that starts as typed, whichever came first.
        let both = "FetchProfile is what fetchProfile returns";
        assert_eq!(one(both, "call fet").as_deref(), Some("chProfile"));
        assert_eq!(one(both, "the Fet").as_deref(), Some("chProfile"));
        // Written two ways after the same letters: no telling which.
        assert_eq!(one("fetchProfile, not fetchprofile", "call fet"), None);
    }

    #[test]
    fn a_word_in_capitals_goes_on_in_capitals() {
        let one = |text, typed| said(&[(text, false)], typed);
        assert_eq!(one("we are offline", "WHY OFFL").as_deref(), Some("INE"));
        assert_eq!(
            one("It's on GitHub", "IS IT ON GIT").as_deref(),
            Some("HUB")
        );
        // Where the conversation starts it in capitals too, it's as written there.
        assert_eq!(one("see HTTPServer", "the HTTP").as_deref(), Some("Server"));
    }

    #[test]
    fn a_phrase_ends_with_its_line() {
        let one = |text, typed| said(&[(text, false)], typed);
        // A list, a heading, a paragraph: the next line is another phrase.
        for text in [
            "- now run the tests\n- open_pr comes next",
            "1. now run the tests\n2. open_pr comes next",
            "## Now run the tests\nopen_pr comes next",
            "now run the tests\n\nopen_pr comes next",
            "now run the tests\r\nopen_pr comes next",
        ] {
            assert_eq!(one(text, "please now run the tests "), None, "{text:?}");
        }
        // Nor do the words matched run across one, there or in what's typed.
        let twice = "now run the tests --twice today";
        assert_eq!(
            one("now run\nthe tests --twice", "now run the tests "),
            None
        );
        assert_eq!(one(twice, "so now run\nthe tests "), None);
        // Within its line it goes on, up to the line's end.
        assert_eq!(
            one(
                "- now run the tests --twice\n- open the PR",
                "now run the tests "
            )
            .as_deref(),
            Some("--twice")
        );
        // The same in the message being typed: its earlier lines are read a line at a time.
        assert_eq!(
            said(&[], "now run the tests --twice\nand now run the tests ").as_deref(),
            Some("--twice")
        );
        assert_eq!(said(&[], "now run the tests\nand now run the tests "), None);
    }

    #[test]
    fn a_phrase_never_crosses_a_tables_cell() {
        let one = |text, typed| said(&[(text, false)], typed);
        for text in [
            "| now run the tests | ci.yml | passed |",
            "|now run the tests|ci.yml|passed|",
            "| now run | the tests ci.yml |",
        ] {
            assert_eq!(one(text, "now run the tests "), None, "{text:?}");
        }
        // Within its cell it goes on, up to the cell's end.
        assert_eq!(
            one(
                "| now run the tests ci.yml | passed |",
                "now run the tests "
            )
            .as_deref(),
            Some("ci.yml")
        );
        assert_eq!(
            one("now run the tests ci.yml", "| now run | the tests "),
            None
        );
    }

    #[test]
    fn marks_are_offered_in_pairs_or_not_at_all() {
        let next = |text| said(&[(text, false)], "why rename the flag to ");
        for (text, offered) in [
            // Both marks, and the sentence's own full stop left out.
            ("rename the flag to `offline_banner`.", "`offline_banner`"),
            ("rename the flag to `offline`.", "`offline`"),
            (
                "rename the flag to **offline_banner**, then",
                "**offline_banner**",
            ),
            (
                "rename the flag to \"offline_banner now\" ok",
                "\"offline_banner now\" ok",
            ),
            ("rename the flag to get_flag() first", "get_flag() first"),
            (
                "rename the flag to [this](docs/a.md) one",
                "[this](docs/a.md) one",
            ),
            // The closing one is past the words offered: neither.
            (
                "rename the flag to `git push origin main`",
                "git push origin",
            ),
            (
                "rename the flag to **offline_banner as we said**",
                "offline_banner as we",
            ),
            (
                "rename the flag to (offline_banner as we said)",
                "offline_banner as we",
            ),
            // The opening one was ahead of the words matched: neither.
            (
                "**rename the flag to offline_banner** soon",
                "offline_banner soon",
            ),
            ("(rename the flag to offline_banner)", "offline_banner"),
            // An apostrophe is no mark.
            ("rename the flag to v2 users' word", "v2 users' word"),
            ("rename the flag to v2 don't break", "v2 don't break"),
        ] {
            assert_eq!(next(text).as_deref(), Some(offered), "{text:?}");
        }
    }

    #[test]
    fn nothing_goes_on_after_a_finished_sentence() {
        let convo = [("Please merge the branch into_main right now", false)];
        assert_eq!(
            said(&convo, "Please merge the branch ").as_deref(),
            Some("into_main right now")
        );
        for typed in [
            "Please merge the branch. ",
            "Please merge the branch? ",
            "Please merge the branch! ",
            "Please merge the branch: ",
            "(Please merge the branch.) ",
            "Please merge the branch.\n",
            "Please merge the branch\n",
            "Please merge the branch\n\n",
            // The sentence ended a word or two back: these words aren't one phrase.
            "Please merge. the branch ",
        ] {
            assert_eq!(said(&convo, typed), None, "{typed:?}");
        }
        // The conversation's own sentence, closed by a bracket or a quote after its mark.
        assert_eq!(
            said(
                &[("(We fixed the sidebar badge.) draft_dot is next", false)],
                "so we fixed the sidebar badge "
            ),
            None
        );
    }

    #[test]
    fn a_phrase_is_offered_only_when_a_name_a_path_or_a_command_comes_next() {
        let next = |text| said(&[(text, false)], "ok now please open the ");
        for (text, offered) in [
            ("now please open the draft_dot file", "draft_dot file"),
            ("now please open the src/main.rs file", "src/main.rs file"),
            ("now please open the README", "README"),
            ("now please open the fetchProfile test", "fetchProfile test"),
            ("now please open the --release build", "--release build"),
            ("now please open the v2 branch", "v2 branch"),
            ("now please open the `cargo test` log", "`cargo test` log"),
        ] {
            assert_eq!(next(text).as_deref(), Some(offered), "{text:?}");
        }
        // Plain words, a capital at the start, a full stop at the end: anybody's guess.
        for text in [
            "now please open the door for them",
            "now please open the Settings page",
            "now please open the door.",
        ] {
            assert_eq!(next(text), None, "{text:?}");
        }
        // Three words of it aren't enough to go on.
        let convo = [("now please open the draft_dot file", false)];
        assert_eq!(said(&convo, "why open the "), None);
        assert_eq!(said(&convo, "so please open the "), None);
        // The conversation went on two ways after those words: no guess.
        let two_ways = [
            ("now please open the draft_dot file", true),
            ("Now please open the draft_dash file", false),
        ];
        assert_eq!(said(&two_ways, "ok now please open the "), None);
    }

    #[test]
    fn nothing_is_offered_for_an_empty_prompt_a_command_or_a_secret() {
        let convo = [("can you look at the sidebar", true), (ANSWER, false)];
        assert_eq!(said(&convo, ""), None);
        assert_eq!(said(&convo, "  "), None);
        assert_eq!(said(&convo, "/offl"), None);
        // Built at run time: nothing shaped like a real key is written in this file.
        let key = format!("sk-{}", "a1b2c3d4e5".repeat(3));
        let leaky = format!("so please use now {key} for it");
        let leaky = [(leaky.as_str(), false)];
        assert_eq!(said(&leaky, "sk-a1b"), None);
        assert_eq!(said(&leaky, "so please use now "), None);
        // A secret an agent was given goes by its name in a mark, and that's no words either.
        trek_core::session_secrets::remember("NEARBY_PIN", "papaya-9071");
        let named = [("so please use now papaya-9071 for it", false)];
        assert_eq!(said(&named, "so please use now "), None);
        assert_eq!(said(&named, "the NEAR"), None);
        assert_eq!(
            said(&[("it was [redacted] by then", false)], "it was reda"),
            None
        );
        // The same words with no secret after them are offered.
        assert_eq!(
            said(
                &[("so please use now cache-9071 for it", false)],
                "so please use now "
            )
            .as_deref(),
            Some("cache-9071 for it")
        );
    }

    #[test]
    fn words_are_runs_of_letters_from_a_letter() {
        assert_eq!(
            words("the 'quoted' fetch_profile, v2-beta... don’t 42x -dash-").collect::<Vec<_>>(),
            [
                "the",
                "quoted",
                "fetch_profile",
                "v2-beta",
                "don’t",
                "x",
                "dash"
            ]
        );
        assert_eq!(word_typed("see v2-be"), Some((4, "v2-be")));
        assert_eq!(word_typed("see 42"), None);
        assert_eq!(word_typed("see "), None);
    }
}
