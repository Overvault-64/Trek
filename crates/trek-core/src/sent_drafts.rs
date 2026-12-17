//! Drafts an agent wrote. Until 0.4.82, what one thread's agent sent another (`send_to_thread`)
//! could end up in the other's message box, unsent, as if the user had typed it and left it.
//! This tells those words from the user's own, where the sender's records prove them.
//!
//! The proof is the call itself: the sender's transcript has a row for each, with the call's
//! arguments (cut to their first couple of hundred bytes), and Claude Code's session file has
//! them whole. Only a whole message, exactly as it was sent and standing by itself between blank
//! lines, is taken to be an agent's. Everything else is the user's.

use serde_json::Value;

/// Trek's tool that sends a message to a thread, as a row or a session file names it after its
/// server (`mcp__trek-orchestrate__send_to_thread`). By itself it may be another server's.
pub const TOOL: &str = "send_to_thread";

/// A message this short is as likely to be the user's own words ("Go on").
const SHORTEST: usize = 12;

/// What a call sent, and to which thread.
fn sent(input: &Value) -> Option<(&str, &str)> {
    let text = |keys: &[&str]| keys.iter().find_map(|k| input.get(*k)?.as_str());
    let to = text(&["id", "thread_id", "thread"])?;
    let prompt = text(&["prompt", "message", "text", "content", "body"])?.trim();
    (prompt.len() >= SHORTEST).then_some((to.trim(), prompt))
}

/// The messages sent to thread `to`, whole: `rows` are the arguments on the sender's
/// `send_to_thread` rows, `calls` those calls' arguments in full, where they're known. A row that
/// was cut short counts only with the call it's the beginning of.
pub fn messages(to: &str, rows: &[String], calls: &[Value]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for row in rows {
        let whole: Vec<Value> = match serde_json::from_str::<Value>(row) {
            Ok(v) => vec![v],
            Err(_) => match row.strip_suffix('…') {
                Some(start) => calls
                    .iter()
                    .filter(|c| c.to_string().starts_with(start))
                    .cloned()
                    .collect(),
                None => vec![],
            },
        };
        for (_, prompt) in whole.iter().filter_map(sent).filter(|(t, _)| *t == to) {
            if !out.iter().any(|o| o == prompt) {
                out.push(prompt.to_string());
            }
        }
    }
    out
}

/// `draft` with `messages` taken out: those found in it, in order, and what's left, as it was.
pub fn take_out(draft: &str, messages: &[String]) -> (Vec<String>, String) {
    const GAP: &str = "\n\n";
    // The longest first: one may begin with another.
    let mut messages: Vec<&String> = messages.iter().filter(|m| !m.is_empty()).collect();
    messages.sort_by_key(|m| std::cmp::Reverse(m.len()));
    let ends = |after: &str| after.trim().is_empty() || after.starts_with(GAP);
    let (mut taken, mut left) = (vec![], Vec::<&str>::new());
    // `from`: where what's being kept began; `at`: where a message may begin.
    let (mut from, mut at) = (0, 0);
    while at < draft.len() {
        let rest = &draft[at..];
        let found = (messages.iter()).find(|m| rest.strip_prefix(m.as_str()).is_some_and(ends));
        if let Some(m) = found {
            if at > from {
                left.push(&draft[from..at - GAP.len()]);
            }
            taken.push((*m).clone());
            let after = &rest[m.len()..];
            at = match after.starts_with(GAP) {
                true => at + m.len() + GAP.len(),
                false => draft.len(),
            };
            from = at;
        } else {
            at = rest.find(GAP).map_or(draft.len(), |g| at + g + GAP.len());
        }
    }
    if taken.is_empty() {
        return (taken, draft.to_string());
    }
    if from < draft.len() {
        left.push(&draft[from..]);
    }
    (taken, left.join(GAP))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const STOP: &str =
        "Stop the benchmark run now.\n\nThe owner wants the disk back; leave what's written.";
    const DOCS: &str = "When the tests pass, also update the docs.";

    fn both() -> Vec<String> {
        vec![STOP.into(), DOCS.into()]
    }

    #[test]
    fn a_draft_thats_the_agents_alone_goes() {
        assert_eq!(
            take_out(STOP, &both()),
            (vec![STOP.to_string()], String::new())
        );
    }

    #[test]
    fn one_joined_from_two_messages_goes_whole() {
        let draft = format!("{DOCS}\n\n{STOP}\n");
        let (taken, left) = take_out(&draft, &both());
        assert_eq!(taken, [DOCS, STOP]);
        assert_eq!(left, "");
    }

    #[test]
    fn the_users_own_words_in_it_stay_as_they_were() {
        let mine = "my  own words,\nover two lines\n\nand a paragraph";
        for (draft, left) in [
            (format!("{mine}\n\n{STOP}"), mine.to_string()),
            (format!("{STOP}\n\n{mine}"), mine.to_string()),
            (
                format!("{mine}\n\n{STOP}\n\nlast word "),
                format!("{mine}\n\nlast word "),
            ),
        ] {
            assert_eq!(take_out(&draft, &both()), (vec![STOP.to_string()], left));
        }
    }

    #[test]
    fn one_that_only_looks_like_it_stays() {
        for draft in [
            // The user went on typing in it, changed it, or wrote something that begins alike.
            format!("{DOCS} And the site."),
            DOCS.replace("docs", "site"),
            "When the tests pass, also update".to_string(),
            format!("Re: {DOCS}"),
            format!("{DOCS}\nin one go"),
            String::new(),
        ] {
            assert_eq!(take_out(&draft, &both()), (vec![], draft.clone()));
        }
    }

    #[test]
    fn a_row_cut_short_needs_the_call_its_the_start_of() {
        let call = json!({"id": "t1", "prompt": STOP});
        let row = format!("{}…", &call.to_string()[..60]);
        let rows = [row];
        assert_eq!(messages("t1", &rows, &[]), Vec::<String>::new());
        assert_eq!(messages("t1", &rows, &[call.clone()]), [STOP]);
        assert_eq!(
            messages("t2", &rows, &[call]),
            Vec::<String>::new(),
            "sent elsewhere"
        );
        let other = json!({"id": "t1", "prompt": DOCS});
        assert_eq!(messages("t1", &rows, &[other]), Vec::<String>::new());
    }

    #[test]
    fn a_whole_row_is_proof_itself_unless_its_a_word_or_two() {
        let row = |v: Value| v.to_string();
        let rows = [
            row(json!({"id": "t1", "prompt": DOCS})),
            row(json!({"thread_id": "t1", "message": format!(" {STOP} ")})),
            row(json!({"id": "t1", "prompt": "Go on"})),
            row(json!({"id": "t2", "prompt": "Something for another thread"})),
            "not a call".into(),
        ];
        assert_eq!(messages("t1", &rows, &[]), [DOCS, STOP]);
    }
}
