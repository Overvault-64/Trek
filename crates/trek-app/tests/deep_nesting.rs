//! Answers nested far deeper than anyone writes, and HTML with pictures in it: drawn whole, by
//! a window on a stack as small as the smallest a window's thread gets.

mod common;

use common::{Trek, open, run};
use gpui_kit::component::text::SelectionFormat;
use gpui_kit::{MouseButton, TestAppContext, point, px};
use trek_agents::AgentEvent;
use trek_core::store::Item;

/// What Windows gives a thread that asks for nothing (and iOS the main one), in a debug build,
/// where a level takes several times the stack it takes in a release build.
const STACK: usize = 1 << 20;

fn on_a_small_stack(test: impl AsyncFnOnce(&mut TestAppContext) + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(STACK)
        .spawn(|| run(test))
        .unwrap()
        .join()
        .unwrap();
}

/// `text` as an answer, arriving in `pieces` with a frame drawn after each. Returns the words
/// the answer's document shows.
fn answer(trek: &Trek, cx: &mut TestAppContext, text: &str, pieces: usize) -> String {
    let id = trek.quiet_thread(cx);
    let size = text.len().div_ceil(pieces);
    let mut rest = text;
    while !rest.is_empty() {
        let mut at = size.min(rest.len());
        while !rest.is_char_boundary(at) {
            at += 1;
        }
        let piece = rest[..at].to_string();
        rest = &rest[at..];
        trek.update(cx, |ws, cx| {
            ws.apply_events(&id, vec![AgentEvent::TextDelta(piece)], cx)
        });
        trek.render(cx);
    }
    let done = vec![
        AgentEvent::TextDone(text.into()),
        AgentEvent::TurnComplete { error: None },
    ];
    trek.update(cx, |ws, cx| ws.apply_events(&id, done, cx));
    trek.render(cx);
    let docs = trek
        .thread_view(cx)
        .read_with(cx, |v, cx| v.markdown_documents(cx));
    let words = docs
        .iter()
        .map(|(_, doc)| doc.read_with(cx, |doc, _| doc.rendered_text().as_str().to_string()));
    words.collect::<Vec<_>>().join("\n")
}

/// `text`, which holds "first" and "last", is read and drawn.
fn draws(text: String) {
    on_a_small_stack(async move |cx| {
        let trek = open(cx);
        let shown = answer(&trek, cx, &text, 1);
        let words: Vec<&str> = shown.split_whitespace().collect();
        assert!(words.contains(&"first"), "{} bytes shown", shown.len());
        assert!(words.contains(&"last"), "{} bytes shown", shown.len());
    });
}

fn nested(open: &str, close: &str, levels: usize) -> String {
    format!(
        "first\n\n{}last{}",
        open.repeat(levels),
        close.repeat(levels)
    )
}

#[test]
fn quotes() {
    draws(nested(">", "", 3000));
    draws(nested("> ", "", 3000));
}

/// Fewer levels than the others: the parser takes seconds over 3,000 of these.
#[test]
fn lists_on_one_line() {
    draws(nested("- ", "", 1500));
    draws(nested("1. ", "", 1500));
    draws(nested("> - ", "", 1500));
}

#[test]
fn lists_line_by_line() {
    let list = |i: usize| {
        format!(
            "{}- {}\n",
            "  ".repeat(i),
            if i == 0 { "first" } else { "last" }
        )
    };
    draws((0..400).map(list).collect());
}

#[test]
fn a_list_item_of_many_paragraphs() {
    draws(format!("- first\n\n{}  last", "  more\n\n".repeat(1000)));
}

#[test]
fn html_lists() {
    draws(nested("<ul><li>", "", 3000));
    draws(nested("<ol><li>a", "</li></ol>", 3000));
}

#[test]
fn html_tables() {
    draws(nested("<table><tr><td>", "", 3000));
    draws(nested("<table><tr><td>", "</td></tr></table>", 3000));
}

#[test]
fn html_blocks_quotes_and_marks() {
    draws(nested("<div>", "</div>", 3000));
    draws(nested("<blockquote>", "</blockquote>", 3000));
    draws(nested("<div><b>", "</b></div>", 1500));
    draws(nested("<svg><tr>", "", 1500));
}

#[test]
fn marks_in_a_line() {
    draws(nested("**a ", "**", 1000));
    draws(nested("*a _b ", "_ *", 1000));
    draws(nested("x <mark>", "</mark>", 1000));
    draws(nested("x <span style=\"color: red\">", "</span>", 1000));
}

/// HTML adds its levels to those of the quotes and lists around it.
#[test]
fn html_inside_quotes_and_lists() {
    for levels in [10, 20, 30, 40] {
        let open = "> - ".repeat(levels / 2);
        draws(format!(
            "first\n\n{open}<ul><li>{}last",
            "<div><ul><li>".repeat(levels)
        ));
    }
}

#[test]
fn an_answer_that_nests_as_it_streams_in() {
    on_a_small_stack(async |cx| {
        let trek = open(cx);
        for open in [">", "- ", "<ul><li>", "<table><tr><td>", "<div>"] {
            let shown = answer(&trek, cx, &nested(open, "", 600), 40);
            assert!(shown.contains("last"), "{open}");
        }
    });
}

/// Every level's word stays, in order, and copies: past the limit too.
#[test]
fn every_word_past_the_limit_is_shown_and_copied() {
    const LEVELS: usize = 90;
    let words: Vec<String> = (0..LEVELS).map(|i| format!("w{i}")).collect();
    let kinds: [fn(usize) -> (String, String); 5] = [
        |i| {
            (
                format!("{} ", ">".repeat(i + 1)),
                format!("\n{}\n", ">".repeat(i + 1)),
            )
        },
        |i| (format!("{}- ", "  ".repeat(i)), "\n".into()),
        |i| {
            (
                format!("{}- ", "  ".repeat(i)),
                format!("\n\n{}**b**\n", "  ".repeat(i + 1)),
            )
        },
        |_| ("<ul><li>".into(), "\n".into()),
        |_| ("<div><p>".into(), "</p>\n".into()),
    ];
    on_a_small_stack(async move |cx| {
        let trek = open(cx);
        for (kind, level) in kinds.into_iter().enumerate() {
            let line = |(i, word): (usize, &String)| {
                let (open, close) = level(i);
                format!("{open}{word}{close}")
            };
            let text: String = words.iter().enumerate().map(line).collect();
            let shown = answer(&trek, cx, &text, 1);
            let is_ours = |word: &&str| word.starts_with('w');
            let got: Vec<&str> = shown.split_whitespace().filter(is_ours).collect();
            assert_eq!(got, words, "kind {kind}");
            let docs = trek
                .thread_view(cx)
                .read_with(cx, |v, cx| v.markdown_documents(cx));
            let (_, doc) = docs.last().unwrap();
            let (plain, source) = doc.update(cx, |doc, cx| {
                doc.select_all(cx);
                let plain = doc.selected_text();
                doc.set_selection_format(SelectionFormat::Source, cx);
                (plain, doc.selected_text())
            });
            let got: Vec<&str> = plain.split_whitespace().filter(is_ours).collect();
            assert_eq!(got, words, "kind {kind}");
            assert_eq!(source.trim_end(), text.trim_end(), "kind {kind}");
        }
    });
}

/// The words of the answer as a drag over all of it selects them: each paragraph answers with
/// what it drew.
fn dragged_over(trek: &Trek, cx: &mut TestAppContext) -> String {
    use gpui_kit::{MouseDownEvent, MouseMoveEvent, MouseUpEvent, PlatformInput};
    let id = trek.read(cx, |ws, _| ws.current_thread().map(|t| t.id.clone()));
    let ix = trek.item_ix(cx, &id.unwrap(), |i| matches!(i, Item::Assistant { .. }));
    let answer = trek.bounds(cx, ("answer", ix)).expect("the answer");
    let from = answer.origin + point(px(1.), px(1.));
    let to = answer.bottom_right() - point(px(1.), px(1.));
    let (button, modifiers) = (MouseButton::Left, Default::default());
    trek.window(cx, |window, cx| {
        for input in [
            PlatformInput::MouseDown(MouseDownEvent {
                button,
                position: from,
                modifiers,
                click_count: 1,
                first_mouse: false,
            }),
            PlatformInput::MouseMove(MouseMoveEvent {
                position: to,
                pressed_button: Some(button),
                modifiers,
            }),
            PlatformInput::MouseUp(MouseUpEvent {
                button,
                position: to,
                modifiers,
                click_count: 1,
            }),
        ] {
            window.dispatch_event(input, cx);
        }
    });
    trek.render(cx);
    trek.window(cx, |window, cx| {
        gpui_kit::base::TextSelection::selected_text(window, cx)
    })
}

/// Blocks from HTML have no position in the text. Cells with pictures shared one layout for it, so
/// the first was drawn with the second's pieces, of which it may have fewer.
#[test]
fn html_with_pictures_is_each_drawn_as_it_is() {
    const PICTURE: &str = "<img src=\"https://example.com/a.png\" width=\"20\">";
    let long = format!("two {PICTURE} three {PICTURE} four");
    for text in [
        format!("<p>one {PICTURE}</p>\n<p>{long}</p>"),
        format!("<p>{long}</p>\n<p>one {PICTURE}</p>"),
        format!("<p>one {PICTURE}</p>\n<ul><li>{long}</li><li>five {PICTURE}</li></ul>"),
        format!("<blockquote><p>one {PICTURE}</p></blockquote>\n<h2>{long}</h2>"),
        format!("<table><tr><td>one {PICTURE}</td><td>{long}</td></tr></table>"),
        format!("<h1>one {PICTURE}</h1>\n<h2>{long}</h2>"),
        format!("<p>one {PICTURE}</p>\n\nand\n\n<p>{long}</p>"),
        format!("- <p>one {PICTURE}</p>\n- <p>{long}</p>"),
    ] {
        run(async |cx| {
            let trek = open(cx);
            let shown = answer(&trek, cx, &text, 1);
            let words = |text: &str| -> Vec<String> {
                let words = text.split(|c: char| !c.is_ascii_alphabetic());
                (words.filter(|w| !w.is_empty()).map(str::to_string)).collect()
            };
            let mut want = words(&shown);
            assert!(want.contains(&"four".to_string()), "{text}");
            let mut got = words(&dragged_over(&trek, cx));
            // A row of cells is dragged over by its corners: in order down the page only.
            want.sort();
            got.sort();
            assert_eq!(got, want, "{text}");
        });
    }
}
