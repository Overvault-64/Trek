//! What a recognizer made of a take: its words, and how long the speaker paused before each
//! where that's known. Pauses are what tells "scratch that" said on its own from the same words
//! inside a sentence, so they come from the sound itself (`Pauses`), not from the recognizer.

use std::fmt;

/// A take's text so far, and the pauses in it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Said {
    pub text: String,
    /// Pauses worth knowing: where in `text` the word after one starts, and its seconds, in
    /// order. `None` where the recognizer doesn't say when a word was heard.
    pub pauses: Option<Vec<(usize, f32)>>,
    /// Not in English, as far as the recognizer knows: it goes in as it was heard.
    pub foreign: bool,
}

impl Said {
    /// The pause before the word at `at`: `None` when pauses aren't known.
    pub fn pause_at(&self, at: usize) -> Option<f32> {
        let pauses = self.pauses.as_ref()?;
        Some(pauses.iter().find(|(p, _)| *p == at).map_or(0., |p| p.1))
    }
}

impl From<String> for Said {
    fn from(text: String) -> Said {
        Said {
            text,
            ..Default::default()
        }
    }
}

impl From<&str> for Said {
    fn from(text: &str) -> Said {
        text.to_string().into()
    }
}

impl fmt::Display for Said {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.text)
    }
}

/// The silences in a take, found as its sound comes: 10 ms at a time, against how loud the room
/// and the voice have been so far.
#[derive(Debug, Default)]
pub struct Pauses {
    /// Samples to a slice, and those of the slice under way.
    slice: usize,
    sum: f32,
    n: usize,
    /// Each slice so far, in dB.
    levels: Vec<f32>,
}

/// A silence shorter than this is a breath between words.
pub const SHORTEST: f32 = 0.25;
const SLICE: f32 = 0.01;

impl Pauses {
    pub fn new(rate: f64) -> Pauses {
        Pauses {
            slice: ((rate * SLICE as f64).round() as usize).max(1),
            ..Default::default()
        }
    }

    pub fn push(&mut self, samples: &[f32]) {
        for s in samples {
            self.sum += s * s;
            self.n += 1;
            if self.n == self.slice {
                let rms = (self.sum / self.n as f32).sqrt();
                self.levels.push(20. * rms.max(1e-6).log10());
                (self.sum, self.n) = (0., 0);
            }
        }
    }

    /// The silences so far, in seconds from the take's start. The threshold sits a third of the
    /// way up from the room's level to the voice's, so a fan or a quiet microphone moves it.
    pub fn found(&self) -> Vec<(f32, f32)> {
        if self.levels.len() < 20 {
            return Vec::new();
        }
        let mut sorted = self.levels.clone();
        sorted.sort_by(f32::total_cmp);
        let at = |part: f32| sorted[((sorted.len() - 1) as f32 * part) as usize];
        let (room, voice) = (at(0.05), at(0.9));
        if voice - room < 6. {
            return Vec::new();
        }
        let quiet = room + (voice - room) / 3.;
        let mut out: Vec<(f32, f32)> = Vec::new();
        let mut from = None;
        // One loud slice in a silence is a click, not a word.
        let loud = |i: usize| {
            self.levels[i] > quiet && self.levels.get(i + 1).is_none_or(|next| *next > quiet)
        };
        for i in 0..=self.levels.len() {
            let silent = i < self.levels.len() && !loud(i);
            match (silent, from) {
                (true, None) => from = Some(i),
                (false, Some(start)) => {
                    let (a, b) = (start as f32 * SLICE, i as f32 * SLICE);
                    if b - a >= SHORTEST {
                        out.push((a, b));
                    }
                    from = None;
                }
                _ => {}
            }
        }
        out
    }
}

/// A word and when it was said, in seconds. A recognizer's times touch, the pause inside one of
/// the two words around it, so they say where words are but not how long the silences were.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    pub start: f32,
    pub end: f32,
}

/// `words` as text, each silence put before the word whose start is nearest to it.
pub fn with_pauses(words: &[Word], silences: &[(f32, f32)]) -> Said {
    let mut before = vec![0f32; words.len()];
    for (a, b) in silences {
        let away = |t: f32| (a - t).max(t - b).max(0.);
        let middle = (a + b) / 2.;
        let nearest = (1..words.len()).min_by(|x, y| {
            let key = |i: usize| (away(words[i].start), (words[i].start - middle).abs());
            key(*x)
                .partial_cmp(&key(*y))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        if let Some(i) = nearest
            && away(words[i].start) < 0.35
        {
            before[i] = before[i].max(b - a);
        }
    }
    let mut text = String::new();
    let mut pauses = Vec::new();
    for (w, pause) in words.iter().zip(before) {
        let word = w.text.trim();
        if word.is_empty() {
            continue;
        }
        let joined = text
            .chars()
            .last()
            .zip(word.chars().next())
            .is_none_or(|(l, r)| crate::segments::unspaced(l) || crate::segments::unspaced(r));
        if !joined {
            text.push(' ');
        }
        if pause > 0. {
            pauses.push((text.len(), pause));
        }
        text.push_str(word);
    }
    Said {
        text,
        pauses: Some(pauses),
        foreign: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(text: &str, start: f32, end: f32) -> Word {
        Word {
            text: text.into(),
            start,
            end,
        }
    }

    #[test]
    fn silences_are_found_against_the_room() {
        let mut p = Pauses::new(1000.);
        let tone = |secs: f32, loud: f32| {
            (0..(secs * 1000.) as usize)
                .map(|i| if i % 2 == 0 { loud } else { -loud })
                .collect::<Vec<_>>()
        };
        // A room with a fan: the pause is as loud as another room's voice.
        for (secs, loud) in [(1., 0.3), (0.6, 0.02), (1., 0.3), (0.1, 0.02), (1., 0.3)] {
            p.push(&tone(secs, loud));
        }
        let found = p.found();
        assert_eq!(found.len(), 1, "{found:?}");
        assert!((found[0].0 - 1.).abs() < 0.03 && (found[0].1 - 1.6).abs() < 0.03);
        let mut even = Pauses::new(1000.);
        even.push(&tone(2., 0.1));
        assert!(even.found().is_empty(), "nothing to tell apart");
    }

    #[test]
    fn a_silence_goes_before_the_word_after_it() {
        let words = [
            word("Fix", 0., 0.4),
            word(" it.", 0.4, 1.4),
            word(" Send", 1.4, 1.7),
            word(" it.", 1.7, 2.),
        ];
        let said = with_pauses(&words, &[(0.7, 1.5)]);
        assert_eq!(said.text, "Fix it. Send it.");
        assert_eq!(said.pause_at(8).map(|p| (p * 10.).round()), Some(8.));
        assert_eq!(said.pause_at(13), Some(0.));
        assert_eq!(Said::from("Fix it.").pause_at(4), None, "not known");
    }
}
