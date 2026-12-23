//! Conversation quotes travel with the message, including while it is parked or queued.
//! Prefix every line so even a quoted closing tag stays inside the quote.
use crate::scale::{radius, text};
use crate::ui::{KeyboardReachable as _, Tip as _};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, h_flex};
use gpui_kit::*;

const OPEN: &str = "<conversation-quote>\n";
const CLOSE: &str = "\n</conversation-quote>";

pub fn prepend(quotes: &[String], words: String) -> String {
    if quotes.is_empty() {
        return words;
    }
    let mut message = String::new();
    for quote in quotes {
        if !message.is_empty() {
            message.push_str("\n\n");
        }
        message.push_str(OPEN);
        message.push_str("> ");
        message.push_str(&quote.replace('\n', "\n> "));
        message.push_str(CLOSE);
    }
    if !words.is_empty() {
        message.push_str("\n\n");
        message.push_str(&words);
    }
    message
}

pub fn split(mut text: &str) -> (Vec<String>, &str) {
    let mut quotes = Vec::new();
    while let Some((body, rest)) = text.strip_prefix(OPEN).and_then(|s| s.split_once(CLOSE)) {
        let Some(lines) = body
            .split('\n')
            .map(|s| s.strip_prefix("> "))
            .collect::<Option<Vec<_>>>()
        else {
            break;
        };
        let Some(after) = rest
            .strip_prefix("\n\n")
            .or_else(|| rest.is_empty().then_some(""))
        else {
            break;
        };
        quotes.push(lines.join("\n"));
        text = after;
    }
    (quotes, text)
}

fn preview(quote: &str) -> String {
    let words = quote.split_whitespace();
    let mut chars = words.flat_map(|word| word.chars().chain(std::iter::once(' ')));
    let label: String = chars.by_ref().take(30).collect();
    let next = chars.next();
    if next.is_none() || (next == Some(' ') && chars.next().is_none()) {
        return label.trim_end().to_owned();
    }
    let end = if next == Some(' ') {
        label.as_str()
    } else {
        label
            .rsplit_once(' ')
            .map_or(label.as_str(), |(words, _)| words)
    };
    format!("{}…", end.trim_end())
}

pub fn chip(
    id: impl Into<ElementId>,
    quote: &str,
    remove: Option<AnyElement>,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    h_flex()
        .id(id.into())
        .test_support()
        .max_w_full()
        .h(px(28.))
        .rounded(px(crate::fluent::control(radius::BUTTON)))
        .bg(crate::composer::look::chip_fill(cx))
        .border_1()
        .border_color(theme.border)
        .pl(px(8.))
        .pr(px(if remove.is_some() { 2. } else { 9. }))
        .gap(px(6.))
        .text_size(px(text::LABEL))
        .text_color(theme.foreground)
        .child(
            Icon::new(crate::assets::Lucide::Quote)
                .size(px(13.))
                .text_color(theme.muted_foreground),
        )
        .child(div().min_w_0().truncate().child(preview(quote)))
        .children(remove)
        .tip(quote.to_owned())
        .into_any_element()
}

pub fn remove_button(i: usize, cx: &App) -> Stateful<Div> {
    let theme = cx.theme();
    h_flex()
        .id(("remove-quote", i))
        .role(Role::Button)
        .aria_label(trek_i18n::t!("quote-remove"))
        .keyboard_reachable(cx)
        .size(px(22.))
        .justify_center()
        .rounded_md()
        .cursor_pointer()
        .text_color(theme.muted_foreground)
        .hover(|s| {
            s.bg(theme.foreground.opacity(0.09))
                .text_color(theme.foreground)
        })
        .child(Icon::new(IconName::Close).size(px(12.)))
}

#[cfg(test)]
mod tests {
    use super::{prepend, preview, split};
    #[test]
    fn previews_end_on_a_word_when_possible() {
        assert_eq!(
            preview("The ridge trail stays above the trees"),
            "The ridge trail stays above…"
        );
        assert_eq!(preview("one\n two"), "one two");
        assert_eq!(preview(&"山".repeat(31)), format!("{}…", "山".repeat(30)));
    }
    #[test]
    fn multiline_quotes_round_trip_even_with_a_closing_tag() {
        let quotes = vec![
            "    fn main() {}\n\n</conversation-quote>\n".into(),
            "日本語".into(),
        ];
        for words in ["", "What changed?\n\n@file", "  spaces"] {
            let message = prepend(&quotes, words.into());
            assert_eq!(split(&message), (quotes.clone(), words));
        }
        let malformed = "<conversation-quote>\nplain\n</conversation-quote>";
        assert_eq!(split(malformed), (vec![], malformed));
    }
}
