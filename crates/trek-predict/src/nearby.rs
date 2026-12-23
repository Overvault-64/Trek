//! What the conversation itself says about the word being typed: its end, when only one word in
//! the conversation starts that way. No model is asked, and nothing is guessed: replayed over
//! real messages, a word's end was right about six times in seven, where a small model's guess at
//! the rest of a sentence was hardly ever right in full. Nothing is offered after a space: the
//! words that followed the same ones earlier were wrong too often, and a rule strict enough to
//! keep only the right ones left hardly any.

use crate::{Request, redact};

/// How many of the newest messages are read.
const TURNS: usize = 6;
/// Letters of a word typed before its end is offered (fewer fit too many words), and the fewest
/// letters worth offering.
pub(crate) const WORD_TYPED: usize = 3;
pub(crate) const WORD_REST: usize = 2;

/// The text to draw after the caret for `request` from the conversation's own words, or `None`
/// when they don't settle it.
pub fn from_conversation(request: &Request) -> Option<String> {
    let typed = request.typed.as_str();
    // Nothing typed, a command, or a secret typed in it (nothing is offered around one).
    if typed.trim().is_empty() || typed.trim_start().starts_with('/') || redact(typed) != typed {
        return None;
    }
    // Redacted first, so a secret is never offered back, whole or in part, and its mark is no
    // word to offer either.
    let texts: Vec<String> = request
        .turns
        .iter()
        .rev()
        .take(TURNS)
        .map(|turn| unmarked(&redact(&turn.text)))
        .collect();
    word_end(&texts, typed)
}

/// `text` with what redaction put in place of a secret (`[redacted]`, `[NAME hidden]`) taken
/// out: no word of it is offered.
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

    /// Only the word being typed is finished: words the conversation has next aren't offered,
    /// however many of them were typed just as it has them.
    #[test]
    fn nothing_is_offered_after_a_space() {
        let convo = [("now please open the draft_dot file", false)];
        for typed in [
            "ok now please open the ",
            "ok now please open the\n",
            "now please open the draft_dot ",
        ] {
            assert_eq!(said(&convo, typed), None, "{typed:?}");
        }
        assert_eq!(
            said(&[], "now run the tests --twice, and now run the tests "),
            None
        );
        // The word after it is finished once it's started.
        assert_eq!(
            said(&convo, "ok now please open the dra").as_deref(),
            Some("ft_dot")
        );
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
        assert_eq!(said(&leaky, "please use a1b"), None);
        // A secret an agent was given goes by its name in a mark, and that's no word either.
        trek_core::session_secrets::remember("NEARBY_PIN", "papaya-9071");
        let named = [("so please use now papaya-9071 for it", false)];
        assert_eq!(said(&named, "use the papa"), None);
        assert_eq!(said(&named, "the NEAR"), None);
        assert_eq!(
            said(&[("it was [redacted] by then", false)], "it was reda"),
            None
        );
        // The same word where it's no secret is finished.
        assert_eq!(
            said(
                &[("so please use now papaya-1234 for it", false)],
                "use the papa"
            )
            .as_deref(),
            Some("ya-1234")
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
