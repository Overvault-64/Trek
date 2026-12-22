//! One text from two recognizers hearing the same take (Apple's, since macOS 26). The writer
//! writes it well, with capitals and stops, but a few seconds behind, and it takes no hints. The
//! spotter is quick and knows the project's names, but gets more words wrong. So the words are
//! the writer's as far as it has got and the spotter's after that, and a name the spotter heard
//! goes in where the writer has something that sounds like it.

use crate::names::{Name, Names, alike, plain};
use crate::said::Word;

/// What each recognizer has said of the take so far.
#[derive(Debug, Default)]
pub struct Fusion {
    writer: Vec<Word>,
    spotter: Vec<Word>,
    /// The spotter's guess at what it hasn't settled.
    guess: String,
}

/// How alike what the writer wrote and the spotter's name must be: "cargo.com" and `Cargo.toml`,
/// not "the wrong file" and `Cargo.toml`.
const ALIKE: f32 = 0.6;

impl Fusion {
    pub fn writer(&mut self, words: Vec<Word>) {
        self.writer.extend(words);
    }

    pub fn spotter(&mut self, words: Vec<Word>) {
        self.guess.clear();
        self.spotter.extend(words);
    }

    pub fn guess(&mut self, text: &str) {
        self.guess = text.to_string();
    }

    /// The take so far. `last`: both are done, so there's nothing to add to the writer's words
    /// (unless it heard none).
    pub fn words(&self, names: &Names, last: bool) -> Vec<Word> {
        let end = self.spotter.last().map_or(0., |w| w.end);
        let heard: Vec<Word> = self
            .spotter
            .iter()
            .cloned()
            .chain(self.guess.split_whitespace().map(|t| Word {
                text: t.to_string(),
                start: end,
                end,
            }))
            .collect();
        if self.writer.is_empty() {
            return heard;
        }
        let pairs = align(&self.writer, &heard);
        let mut out = spot(&self.writer, &heard, &pairs, names);
        if !last {
            out.extend(rest(&self.writer, &heard, &pairs));
        }
        out
    }
}

/// The spotter's words past what the writer has: after the last word both have.
fn rest(writer: &[Word], heard: &[Word], pairs: &[(usize, usize)]) -> Vec<Word> {
    let done = writer.last().map_or(0., |w| w.end);
    let from = match pairs.last() {
        // The writer's words after the last shared one stand for as many of the spotter's.
        Some((w, h)) => h + (writer.len() - w),
        None => heard.partition_point(|w| w.end <= done),
    };
    heard.get(from..).unwrap_or(&[]).to_vec()
}

/// Which words of `a` and `b` are the same, in order: as few changes between them as can be.
pub(crate) fn align(a: &[Word], b: &[Word]) -> Vec<(usize, usize)> {
    let (x, y): (Vec<String>, Vec<String>) = (
        a.iter().map(|w| plain(&w.text)).collect(),
        b.iter().map(|w| plain(&w.text)).collect(),
    );
    let wide = y.len() + 1;
    let mut cost = vec![0u32; (x.len() + 1) * wide];
    for i in 0..=x.len() {
        for j in 0..=y.len() {
            cost[i * wide + j] = if i == 0 || j == 0 {
                (i + j) as u32
            } else {
                let same = u32::from(x[i - 1] != y[j - 1]);
                (cost[(i - 1) * wide + j - 1] + same)
                    .min(cost[(i - 1) * wide + j] + 1)
                    .min(cost[i * wide + j - 1] + 1)
            };
        }
    }
    // `b` may go on past `a` (the writer is behind): end where `a` fits best.
    let mut j = (0..=y.len())
        .min_by_key(|j| cost[x.len() * wide + j])
        .unwrap_or(0);
    let mut i = x.len();
    let mut pairs = Vec::new();
    while i > 0 && j > 0 {
        let here = cost[i * wide + j];
        let diagonal = cost[(i - 1) * wide + j - 1];
        if x[i - 1] == y[j - 1] && here == diagonal {
            pairs.push((i - 1, j - 1));
            (i, j) = (i - 1, j - 1);
        } else if here == diagonal + 1 {
            (i, j) = (i - 1, j - 1);
        } else if here == cost[(i - 1) * wide + j] + 1 {
            i -= 1;
        } else {
            j -= 1;
        }
    }
    pairs.reverse();
    pairs
}

/// The writer's words, with the names the spotter heard among them.
fn spot(writer: &[Word], heard: &[Word], pairs: &[(usize, usize)], names: &Names) -> Vec<Word> {
    let mut out = writer.to_vec();
    // The writer's words from here on have been seen to.
    let mut limit = writer.len();
    // From the end, so the places before a change stay where they are.
    for (h, word) in heard.iter().enumerate().rev() {
        let core = word
            .text
            .trim()
            .trim_end_matches(['.', ',', '?', '!', ';', ':']);
        let Some(name) = names.exact(core) else {
            continue;
        };
        // The writer's words between the ones both have on either side of the name.
        let next = pairs.iter().find(|p| p.1 >= h);
        if let Some((w, at)) = next
            && *at == h
        {
            // It heard the same letters: only how they're written differs.
            if *w < limit {
                out[*w].text = put(&out[*w].text, &out[*w].text, name);
                limit = *w;
            }
            continue;
        }
        let from = pairs.iter().rev().find(|p| p.1 < h).map_or(0, |p| p.0 + 1);
        let to = next.map_or(writer.len(), |p| p.0).min(limit);
        let mut best: Option<(f32, usize, usize)> = None;
        for a in from..to {
            for b in a + 1..=to.min(a + 6) {
                let said: String = writer[a..b].iter().map(|w| plain(&w.text)).collect();
                let near = alike(&said, &plain(core));
                if near >= ALIKE && best.is_none_or(|(n, ..)| near > n) {
                    best = Some((near, a, b));
                }
            }
        }
        if let Some((_, a, b)) = best {
            let text = put(&writer[a].text, &writer[b - 1].text, name);
            let (start, end) = (writer[a].start, writer[b - 1].end);
            out.splice(a..b, [Word { text, start, end }]);
            limit = a;
        }
    }
    out
}

/// `name` in place of the writer's words from `first` to `last`: with the space before them and
/// the stop after.
fn put(first: &str, last: &str, name: &Name) -> String {
    let space = if first.starts_with(char::is_whitespace) {
        " "
    } else {
        ""
    };
    let stop: String = {
        let t = last.trim_end();
        let core = t.trim_end_matches(['.', ',', '?', '!', ';', ':']);
        t[core.len()..].to_string()
    };
    format!("{space}{}{stop}", name.shown)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::names::Kind;

    /// `text` as a recognizer's words, a fifth of a second each.
    fn words(text: &str) -> Vec<Word> {
        text.split_inclusive(' ')
            .enumerate()
            .map(|(i, w)| Word {
                text: format!(" {}", w.trim()),
                start: i as f32 * 0.2,
                end: (i + 1) as f32 * 0.2,
            })
            .collect()
    }

    fn text(words: &[Word]) -> String {
        words
            .iter()
            .map(|w| w.text.trim())
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn names() -> Names {
        let mut n = Names::new();
        n.add(Kind::File, "Cargo.toml");
        n.add(Kind::Symbol, "ensure_permission");
        n.add(Kind::Branch, "trek/better-dictation");
        n.add(Kind::Branch, "origin/main");
        n.add(Kind::Model, "Opus");
        n
    }

    fn fused(writer: &str, spotter: &str) -> String {
        let mut f = Fusion::default();
        f.writer(words(writer));
        f.spotter(words(spotter));
        text(&f.words(&names(), true))
    }

    #[test]
    fn a_name_the_spotter_heard_goes_into_the_writers_text() {
        assert_eq!(
            fused(
                "Bump the version in cargo.com.",
                "Bump the version in Cargo.toml"
            ),
            "Bump the version in Cargo.toml."
        );
        assert_eq!(
            fused(
                "Rebase the trek better dictation branch on origin, Maine.",
                "Replace the trek/better-dictation brand on origin/main"
            ),
            "Rebase the trek/better-dictation branch on origin/main."
        );
        assert_eq!(
            fused(
                "Is sonnet faster than opus for this?",
                "Is sonic faster than Opus for this"
            ),
            "Is sonnet faster than Opus for this?"
        );
    }

    #[test]
    fn the_spotters_other_words_and_far_off_names_stay_out() {
        assert_eq!(
            fused("Fix the wrong file first.", "Fix Cargo.toml first"),
            "Fix the wrong file first."
        );
        assert_eq!(fused("Rebase it now.", "Replace it now"), "Rebase it now.");
    }

    #[test]
    fn the_spotter_runs_ahead_until_the_writer_catches_up() {
        let mut f = Fusion::default();
        f.guess("why does the");
        assert_eq!(text(&f.words(&names(), false)), "why does the");
        f.guess("why does the bill fail on");
        f.writer(words("Why does the build"));
        assert_eq!(
            text(&f.words(&names(), false)),
            "Why does the build fail on"
        );
        f.writer(words("fail on Windows?"));
        f.spotter(words("why does the bill fail on windows"));
        assert_eq!(
            text(&f.words(&names(), true)),
            "Why does the build fail on Windows?"
        );
    }

    #[test]
    fn a_take_only_the_spotter_heard_is_kept() {
        let mut f = Fusion::default();
        f.spotter(words("yes"));
        assert_eq!(text(&f.words(&names(), true)), "yes");
    }
}
