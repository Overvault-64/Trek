//! What each Claude model takes on Anthropic's Messages API: how it's asked to think, the effort
//! levels it accepts, and how long an answer may be. A setting a model doesn't know is a 400, so a
//! request is shaped by its model's version (platform.claude.com, "Effort" and "Thinking").

use trek_core::Effort;

/// How a model is asked to think.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Thinking {
    /// `adaptive`: the model decides, and the effort says how hard to try. From 4.6 on.
    Adaptive,
    /// `enabled` with a token budget. Before 4.6.
    Budget,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClaudeModel {
    pub thinking: Thinking,
    /// The levels `output_config.effort` accepts; none on models that don't take it.
    pub efforts: &'static [Effort],
    /// The most tokens one answer may use.
    pub max_output: u64,
}

impl ClaudeModel {
    /// `model`'s settings, by its version. A Claude model Trek can't read a version from is taken
    /// for a new one.
    pub fn of(model: &str) -> ClaudeModel {
        use Effort::*;
        let (family, version) =
            trek_core::catalog::claude_version(model).unwrap_or_else(|| (String::new(), (99, 0)));
        if version >= (4, 6) {
            return ClaudeModel {
                thinking: Thinking::Adaptive,
                // `xhigh` came with 4.7.
                efforts: if version == (4, 6) {
                    &[Low, Medium, High, Max]
                } else {
                    &[Low, Medium, High, XHigh, Max]
                },
                max_output: 128_000,
            };
        }
        let opus = family == "opus";
        ClaudeModel {
            thinking: Thinking::Budget,
            efforts: if opus && version == (4, 5) {
                &[Low, Medium, High]
            } else {
                &[]
            },
            max_output: match version {
                (4, 0..=4) if opus => 32_000,
                v if v < (3, 7) => 8_192,
                _ => 64_000,
            },
        }
    }

    /// The `output_config.effort` for `effort`, on a model that takes one.
    pub fn effort(&self, effort: Effort) -> Option<Effort> {
        (!self.efforts.is_empty()).then(|| effort.clamp_to(self.efforts))
    }

    /// The `budget_tokens` for `effort`, on a model that takes one; `None` leaves thinking off.
    pub fn budget(&self, effort: Effort) -> Option<u64> {
        (self.thinking == Thinking::Budget && effort >= Effort::Low).then_some(match effort {
            Effort::Low => 2048,
            Effort::Medium => 8192,
            _ => 16000,
        })
    }
}

/// Room for the notes a model writes before its context is cleared. Its thinking comes out of the
/// same limit: Anthropic measured summaries that never came with less than this.
pub fn notes_limit(effort: Effort) -> u64 {
    if effort >= Effort::XHigh {
        64_000
    } else {
        16_000
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_model_gets_only_settings_it_takes() {
        use Effort::*;
        let of = ClaudeModel::of;
        for id in [
            "claude-opus-5-6",
            "claude-sonnet-5-6",
            "claude-haiku-5-5",
            "claude-fable-5-2",
            "claude-opus-4-7",
            "claude-next",
        ] {
            let m = of(id);
            assert_eq!(m.thinking, Thinking::Adaptive, "{id}");
            assert_eq!(m.effort(XHigh), Some(XHigh), "{id}");
            assert_eq!(m.effort(Off), Some(Low), "{id}: it can't stop thinking");
            assert_eq!((m.budget(High), m.max_output), (None, 128_000), "{id}");
        }
        for id in ["claude-opus-4-6", "claude-sonnet-4-6"] {
            assert_eq!(of(id).thinking, Thinking::Adaptive, "{id}");
            assert_eq!(of(id).effort(XHigh), Some(High), "{id}");
            assert_eq!(of(id).effort(Max), Some(Max), "{id}");
        }
        let opus_4_5 = of("claude-opus-4-5-20251101");
        assert_eq!(opus_4_5.effort(Max), Some(High));
        assert_eq!(opus_4_5.budget(Medium), Some(8192));
        assert_eq!(opus_4_5.max_output, 64_000);
        let haiku = of("claude-haiku-4-5-20251001");
        assert_eq!((haiku.effort(High), haiku.budget(Off)), (None, None));
        assert_eq!(
            (haiku.budget(High), haiku.max_output),
            (Some(16000), 64_000)
        );
        assert_eq!(of("claude-opus-4-1").max_output, 32_000);
    }

    #[test]
    fn notes_have_more_room_when_the_model_thinks_harder() {
        assert_eq!(notes_limit(Effort::Medium), 16_000);
        assert_eq!(notes_limit(Effort::XHigh), 64_000);
        assert_eq!(notes_limit(Effort::Max), 64_000);
    }
}
