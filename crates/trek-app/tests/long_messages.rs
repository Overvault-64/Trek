//! A very long message of the user's own (a pasted log): folded, opened, copied, found and drawn
//! without the window waiting for all of it.

mod common;

use std::time::{Duration, Instant};

use common::{Trek, mock, open, run, store_items};
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    ElementId, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels,
    PlatformInput, Point, TestAppContext, accesskit::Role, point, px,
};
use trek_app::workspace::Route;
use trek_core::store::Item;

fn user(text: String) -> Item {
    Item::User {
        text,
        images: vec![],
        at: Some(1_759_400_000_000),
        resume: None,
        aside: false,
    }
}

/// A made-up log of `lines` lines of about 83 characters.
fn log(lines: usize) -> String {
    (0..lines).map(|n| format!("2026-01-05T10:00:{:02}Z INFO  worker-{:03} step {n:06} finished, {} rows copied to shelf {:02}\n", n % 60, n % 512, n * 37 % 9_973, n % 41)).collect()
}

/// A thread holding `items`, stored but not opened.
fn stored(trek: &Trek, cx: &mut TestAppContext, items: Vec<Item>) -> String {
    trek.update(cx, |ws, cx| {
        let t = ws
            .store
            .create_thread(
                Some(&trek.project),
                mock(),
                None,
                trek_core::Effort::Medium,
                trek_core::HandHolding::Auto,
            )
            .expect("thread");
        store_items(&ws.store, &t.id, items);
        ws.reload(cx);
        t.id
    })
}

async fn show(trek: &Trek, cx: &mut TestAppContext, id: &str) {
    trek.update(cx, |ws, cx| ws.navigate(Route::Thread(id.into()), cx));
    trek.wait(cx, "the history", |ws| {
        ws.live.get(id).is_some_and(|l| l.loaded && !l.loading)
    })
    .await;
    trek.render(cx);
}

/// The id of part `part` of the message at transcript index 0, or of an element of it.
fn part(id: &str, part: u64) -> ElementId {
    match part {
        0 => ElementId::NamedInteger(id.to_string().into(), 0),
        _ => ElementId::NamedInteger(format!("{id}-part").into(), part),
    }
}

/// The transcript's text as laid out for the screen, a run each, as a screen reader has it.
fn read_out(trek: &Trek, cx: &mut TestAppContext) -> Vec<String> {
    trek.window(cx, |window, _| window.activate_a11y());
    trek.render(cx);
    trek.render(cx);
    trek.window(cx, |window, _| window.last_a11y_tree())
        .expect("a tree")
        .nodes
        .iter()
        .filter(|(_, n)| n.role() == Role::Label)
        .filter_map(|(_, n)| n.value().map(str::to_string))
        .collect()
}

fn scroll_to(trek: &Trek, cx: &mut TestAppContext, row: usize, down: Pixels) {
    let scroller = trek.thread_view(cx).read_with(cx, |v, _| v.scroller());
    scroller.update(cx, |s, cx| assert!(s.scroll_into_item(row, down, cx)));
    trek.render(cx);
}

fn drag(trek: &Trek, cx: &mut TestAppContext, from: Point<Pixels>, to: Point<Pixels>) -> String {
    let (button, modifiers) = (MouseButton::Left, Modifiers::default());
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

#[test]
fn a_very_long_message_lays_out_what_it_shows_folded_and_open() {
    run(async |cx| {
        let trek = open(cx);
        let text = log(20_000);
        let id = stored(&trek, cx, vec![user(text.clone())]);
        show(&trek, cx, &id).await;
        assert_eq!(trek.rows(cx), ["user"]);
        let laid_out = |cx: &mut TestAppContext| -> usize {
            read_out(&trek, cx).iter().map(String::len).sum()
        };
        assert!(laid_out(cx) < 10_000, "{} bytes, folded", laid_out(cx));
        let folded = trek
            .bounds(cx, ("user-text", 0usize))
            .expect("its first lines");

        trek.click(cx, ("user-more", 0usize));
        trek.render(cx);
        let rows = trek.rows(cx).len();
        assert!(rows > 400, "{rows} rows");
        assert!(laid_out(cx) < 40_000, "{} bytes, open", laid_out(cx));
        let open = trek
            .bounds(cx, ("user-text", 0usize))
            .expect("its first part");
        assert!(open.size.height > folded.size.height * 2.);
        // Its end is there too, and folds it again.
        let scroller = trek.thread_view(cx).read_with(cx, |v, _| v.scroller());
        scroller.update(cx, |s, cx| s.scroll_to_end(cx));
        let last = text.lines().last().expect("a line");
        assert!(read_out(&trek, cx).iter().any(|t| t.ends_with(last)));
        trek.click(cx, ("user-more", 0usize));
        trek.render(cx);
        assert_eq!(trek.rows(cx), ["user"]);
        assert_eq!(
            trek.bounds(cx, ("user-text", 0usize)).map(|b| b.size),
            Some(folded.size)
        );
        // And from its top.
        trek.click(cx, ("user-more", 0usize));
        trek.render(cx);
        trek.click(cx, ("user-less", 0usize));
        trek.render(cx);
        assert_eq!(trek.rows(cx), ["user"]);
    });
}

#[test]
fn copy_and_edit_take_all_of_a_long_message() {
    run(async |cx| {
        let trek = open(cx);
        let text = log(400);
        let id = stored(&trek, cx, vec![user(text.clone())]);
        show(&trek, cx, &id).await;
        for _ in ["folded", "open"] {
            let row = trek.rows(cx).len() as u64 - 1;
            trek.window(cx, |window, cx| window.hover(part("user-msg", row), cx));
            trek.render(cx);
            trek.click(cx, ("copy-user", 0usize));
            let copied = cx.read_from_clipboard().and_then(|c| c.text());
            assert!(copied.as_deref() == Some(&text));
            cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(String::new()));
            trek.click(cx, ("user-more", 0usize));
            let scroller = trek.thread_view(cx).read_with(cx, |v, _| v.scroller());
            scroller.update(cx, |s, cx| s.scroll_to_end(cx));
            trek.render(cx);
        }
        trek.window(cx, |window, cx| window.hover(("user-msg", 0usize), cx));
        trek.render(cx);
        trek.click(cx, ("edit-user", 0usize));
        // The composer leaves off space at the end, of a short one too.
        assert!(trek.composer_text(cx) == text.trim_end());
    });
}

#[test]
fn a_search_opens_a_folded_message_at_the_match() {
    run(async |cx| {
        let trek = open(cx);
        // One that's a single row when it's open, and one in parts.
        for (lines, at) in [(150, 120), (20_000, 700)] {
            let mut text: Vec<String> = log(lines).lines().map(str::to_string).collect();
            text[at] = format!("the **plumbago{lines}** `shelf` fell");
            let id = stored(&trek, cx, vec![user(text.join("\n"))]);
            trek.update(cx, |ws, cx| {
                let hits = ws
                    .store
                    .search(&format!("plumbago{lines}"), 5)
                    .expect("hits");
                let hit = hits.iter().find(|h| h.position.is_some());
                ws.open_hit(hit.expect("the message"), cx);
            });
            trek.wait(cx, "the history", |ws| {
                ws.live.get(&id).is_some_and(|l| l.loaded && !l.loading)
            })
            .await;
            trek.render(cx);
            let rows = trek.rows(cx).len() as u64;
            assert_eq!(rows > 1, lines > 150);
            // The parts laid out, by the line each starts at, and where each is drawn.
            let mut parts: Vec<(usize, usize)> = read_out(&trek, cx)
                .iter()
                .filter_map(|run| {
                    let first = run.lines().next()?;
                    let start = text.iter().position(|l| l == first)?;
                    Some((start, run.lines().count()))
                })
                .collect();
            parts.sort();
            let drawn: Vec<_> = trek.window(cx, |window, _| {
                let part = |n| window.try_find(part("user-text", n));
                (0..rows).filter_map(part).map(|e| e.bounds()).collect()
            });
            assert_eq!(parts.len(), drawn.len());
            let view = trek.bounds(cx, "transcript-scroll").expect("the thread");
            let line = parts.iter().zip(&drawn).find_map(|((start, lines), b)| {
                let down = at.checked_sub(*start).filter(|n| n < lines)?;
                let line = b.size.height / *lines as f32;
                Some(point(
                    b.left() + px(1.),
                    b.top() + line * (down as f32 + 0.5),
                ))
            });
            let line = line.expect("the match is laid out");
            assert!(view.contains(&line), "{line:?} in {view:?}");
        }
    });
}

#[test]
fn a_selection_over_two_parts_copies_as_the_message_reads() {
    run(async |cx| {
        let trek = open(cx);
        for text in [log(1_000), "0123456789abcdef".repeat(4_000)] {
            let id = stored(&trek, cx, vec![user(text.clone())]);
            show(&trek, cx, &id).await;
            trek.click(cx, ("user-more", 0usize));
            trek.render(cx);
            // Where the second part ends and the third begins.
            scroll_to(&trek, cx, 2, px(0.));
            let line = trek.bounds(cx, part("user-text", 2)).expect("a part");
            let scroller = trek.thread_view(cx).read_with(cx, |v, _| v.scroller());
            scroller.update(cx, |s, cx| {
                _ = s.scroll_into_item(1, line.size.height - px(200.), cx)
            });
            trek.render(cx);
            let (above, below) = (
                trek.bounds(cx, part("user-text", 1)).expect("the second"),
                trek.bounds(cx, part("user-text", 2)).expect("the third"),
            );
            assert_eq!(above.bottom(), below.top(), "no gap between two parts");
            let copied = drag(
                &trek,
                cx,
                point(above.left() + px(2.), above.bottom() - px(30.)),
                point(below.right() - px(2.), below.top() + px(30.)),
            );
            assert!(copied.len() > 150, "{copied:?}");
            assert!(text.contains(&copied), "{copied:?}");
            assert!(trek.visible(cx, "quote-add"));
            trek.window(cx, |window, cx| {
                window.scroll(
                    "transcript-scroll",
                    gpui_kit::ScrollDelta::Pixels(point(px(0.), px(-80.))),
                    cx,
                );
            });
            assert!(!trek.visible(cx, "selection-actions"));
        }
    });
}

/// How long a thread with a long message takes to open and to draw again. Not a check: run it by
/// name with `--ignored --nocapture`.
#[test]
#[ignore = "prints timings"]
fn timings() {
    run(async |cx| {
        let trek = open(cx);
        let redraw = |cx: &mut TestAppContext| {
            let mut took: Vec<Duration> = (0..5)
                .map(|_| {
                    let from = Instant::now();
                    trek.render(cx);
                    from.elapsed()
                })
                .collect();
            took.sort();
            took[2]
        };
        eprintln!("empty: redraw {:?}", redraw(cx));
        for lines in [120, 600, 3_600, 105_585] {
            let text = log(lines);
            let size = text.len();
            let id = stored(&trek, cx, vec![user(text)]);
            let from = Instant::now();
            show(&trek, cx, &id).await;
            let opened = from.elapsed();
            let folded = redraw(cx);
            let from = Instant::now();
            trek.click(cx, ("user-more", 0usize));
            trek.render(cx);
            let more = from.elapsed();
            let all = redraw(cx);
            let scroller = trek.thread_view(cx).read_with(cx, |v, _| v.scroller());
            let from = Instant::now();
            scroller.update(cx, |s, cx| s.scroll_to_end(cx));
            trek.render(cx);
            let end = from.elapsed();
            eprintln!(
                "{size} characters, {lines} lines: open {opened:?}, redraw folded {folded:?}, show all {more:?}, redraw open {all:?}, jump to end {end:?}"
            );
        }
        for (what, text) in [
            ("one line of 300,000", "0123456789abcdef".repeat(18_750)),
            (
                "one paragraph of 300,000",
                "some words go on ".repeat(17_650),
            ),
        ] {
            let id = stored(&trek, cx, vec![user(text)]);
            let from = Instant::now();
            show(&trek, cx, &id).await;
            let opened = from.elapsed();
            eprintln!(
                "message, {what}: open {opened:?}, redraw folded {:?}",
                redraw(cx)
            );
            trek.click(cx, ("user-more", 0usize));
            eprintln!("message, {what}: redraw open {:?}", redraw(cx));
        }
        for size in [30_000, 300_000] {
            let id = stored(
                &trek,
                cx,
                vec![
                    user("Go on.".into()),
                    Item::Assistant {
                        text: "some words go on ".repeat(size / 17),
                    },
                ],
            );
            let from = Instant::now();
            show(&trek, cx, &id).await;
            let opened = from.elapsed();
            eprintln!(
                "answer, one paragraph of {size}: open {opened:?}, redraw {:?}",
                redraw(cx)
            );
        }
    });
}
