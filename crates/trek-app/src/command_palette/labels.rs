//! A command has one row. Either language can give it its best match.

use super::{Action, Entry, Glyph, Group, HandHolding, PanelTool, score};
use gpui_kit::SharedString;
use trek_core::basecamp::Range;
use trek_i18n as i18n;

pub(super) struct PaletteCommand {
    pub entry: Entry,
    pub english: String,
}

impl PaletteCommand {
    pub fn new(glyph: Glyph, label: Name, action: Action) -> Self {
        Self {
            entry: Entry::new(Group::Commands, glyph, label.display, action),
            english: label.english,
        }
    }

    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.entry = self.entry.hint(hint);
        self
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.entry.checked = checked;
        self
    }
}

pub(super) struct Name {
    pub display: String,
    pub english: String,
}

impl Name {
    pub fn plain(text: impl Into<String>) -> Self {
        let display = text.into();
        Self {
            english: display.clone(),
            display,
        }
    }

    pub fn map(self, format: impl Fn(String) -> String) -> Self {
        Self {
            display: format(self.display),
            english: format(self.english),
        }
    }
}

pub(super) fn name(key: &str) -> Name {
    let display = i18n::text(key);
    if i18n::current() == i18n::english() {
        return Name::plain(display);
    }
    Name {
        display,
        english: i18n::english_text(key),
    }
}

pub(super) fn with_name(key: &str, arg: &str, value: Name) -> Name {
    let display = i18n::text_with(key, &[(arg, value.display.into())]);
    if i18n::current() == i18n::english() {
        return Name::plain(display);
    }
    Name {
        display,
        english: i18n::english_text_with(key, &[(arg, value.english.into())]),
    }
}

pub(super) fn best_score(query: &str, display: &str, english: &str, keywords: &str) -> Option<u32> {
    let local = score(query, display, keywords);
    if display == english || query.is_empty() {
        local
    } else {
        local.max(score(query, english, keywords))
    }
}

pub(super) fn range_key(range: Range) -> &'static str {
    match range {
        Range::Today => "palette-today",
        Range::Week => "palette-week",
        Range::Month => "palette-month",
        Range::All => "palette-all",
        Range::Custom { .. } => "palette-custom",
    }
}

pub(super) fn level_key(level: HandHolding) -> &'static str {
    match level {
        HandHolding::Supervised => "palette-supervised",
        HandHolding::AutoAcceptEdits => "palette-edits",
        HandHolding::Auto => "palette-auto",
        HandHolding::FullAccess => "palette-full",
    }
}

pub(super) fn tool_name(tool: PanelTool) -> Name {
    match tool {
        PanelTool::Explorer => name("palette-explorer"),
        PanelTool::Terminal => name("palette-terminal"),
        PanelTool::SideChat => name("palette-side-chat"),
        PanelTool::Simulator => name("palette-simulator"),
        _ => Name::plain(tool.label()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn italian_commands_match_either_name_at_full_rank() {
        i18n::test::preview(true);
        i18n::apply(Some("it"));
        for (command, italian, english) in [
            (name("palette-new-thread"), "Nuovo thread", "New thread"),
            (
                with_name("palette-open-item", "item", tool_name(PanelTool::SideChat)),
                "Apri Chat laterale",
                "Open Side chat",
            ),
        ] {
            assert_eq!(command.display, italian);
            for query in [italian, english] {
                assert_eq!(
                    best_score(query, &command.display, &command.english, ""),
                    score(query, query, "")
                );
            }
        }
        i18n::set(i18n::english());
        i18n::test::preview(false);
    }
}
