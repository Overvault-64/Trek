//! Every message saved on this computer, read and drawn as Trek reads and draws it. Run by
//! `python3 script/saved-texts.py`, which makes the copy of the database this works on, with no
//! network, and deletes it. What it prints is counts and places in Trek's code: never a text, a
//! title, a path or a name.

mod common;
mod readers;

use common::{Trek, mock, open, run};
use gpui_kit::TestAppContext;
use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use trek_app::workspace::Route;
use trek_core::store::{Item, Store};
use trek_core::{Effort, HandHolding};

/// How many items a thread drawn here has, and how many threads a window draws.
const ITEMS: usize = 12;
const THREADS: usize = 25;

/// Where in the code a panic was, as anyone may read it: a file of Trek's, or a crate's.
fn place(at: &std::panic::Location) -> String {
    let file = at.file().replace('\\', "/");
    let from = ["/crates/", "/vendor/", "/registry/src/", "/library/"];
    let cut = from.iter().find_map(|f| file.find(f)).map_or(0, |i| i + 1);
    let shown = match file.starts_with('/') && cut == 0 {
        true => "elsewhere",
        false => &file[cut..],
    };
    format!("{shown}:{}", at.line())
}

fn texts(item: &Item) -> Vec<&str> {
    match item {
        Item::User { text, .. }
        | Item::Assistant { text, .. }
        | Item::Reasoning { text, .. }
        | Item::Limit { text, .. } => vec![text],
        Item::Notice { text, .. } | Item::Error { text, .. } => vec![text],
        Item::Tool {
            title,
            detail,
            output,
            ..
        } => vec![title, detail, output],
        _ => vec![],
    }
}

fn read(item: &Item) {
    let mut options = markdown::ParseOptions::gfm();
    options.constructs.math_text = true;
    options.constructs.math_flow = true;
    let texts = texts(item);
    for (n, text) in texts.iter().enumerate() {
        let half = text.floor_char_boundary(text.len() / 2);
        let part = text.floor_char_boundary(half / 2)..half;
        readers::all(
            text,
            texts[(n + 1) % texts.len()].get(..100).unwrap_or(""),
            part,
            &[],
        );
        // As it streamed in, for one of a length that doesn't take the day.
        for eighth in 1..8 * usize::from(text.len() < 50_000) {
            let to = text.floor_char_boundary(text.len() * eighth / 8);
            let _ = markdown::to_mdast(&text[..to], &options);
        }
        markdown::to_mdast(text, &options).unwrap();
    }
}

/// A thread of `items` from top to bottom; how many rows it had.
fn draw(trek: &Trek, cx: &mut TestAppContext, items: &[Item]) -> usize {
    trek.update(cx, |ws, cx| {
        let (effort, level) = (Effort::Medium, HandHolding::Auto);
        let thread = ws
            .store
            .create_thread(Some(&trek.project), mock(), None, effort, level);
        let id = thread.unwrap().id;
        // Before the thread is opened: it is read once.
        let ids: Vec<String> = (0..items.len()).map(|n| format!("{id}-{n}")).collect();
        let rows = ids.iter().map(String::as_str).zip(items);
        ws.store.append_items(&id, rows).unwrap();
        ws.reload(cx);
        ws.navigate(Route::Thread(id), cx);
    });
    trek.render(cx);
    let scroller = trek.thread_view(cx).read_with(cx, |v, _| v.scroller());
    let rows = trek.rows(cx).len();
    for row in 0..rows {
        scroller.update(cx, |s, cx| _ = s.scroll_to_item(row, cx));
        trek.render(cx);
    }
    rows
}

/// What was done so far, and what went wrong where.
#[derive(Default)]
struct Done {
    items: usize,
    threads: usize,
    rows: usize,
    slow: usize,
    /// Where the last panic was.
    last: String,
    failed: BTreeMap<String, usize>,
}

#[test]
#[ignore = "reads a copy of this computer's chats: python3 script/saved-texts.py"]
fn every_saved_message_is_read_and_drawn() {
    let set = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("{name} isn't set"));
    let number = |name: &str| set(name).parse::<usize>().unwrap();
    let store = Store::open(std::path::Path::new(&set("TREK_SAVED_DB"))).unwrap();
    let (part, parts) = (number("TREK_SAVED_PART"), number("TREK_SAVED_PARTS"));
    let (from, at) = (number("TREK_SAVED_FROM"), set("TREK_SAVED_AT"));
    let done = Arc::new(Mutex::new(Done::default()));
    let hears = done.clone();
    std::panic::set_hook(Box::new(move |info| {
        let at = info.location().map(place).unwrap_or_default();
        hears.lock().unwrap_or_else(|e| e.into_inner()).last = at;
    }));
    let mut waiting = vec![];
    let mut n = 0;
    for thread in store.threads().unwrap() {
        let mut all = store.items(&thread.id).unwrap();
        while !all.is_empty() {
            let rest = all.split_off(all.len().min(ITEMS));
            if n % parts == part && n / parts >= from {
                waiting.push((n / parts, all));
            }
            n += 1;
            all = rest;
        }
        while waiting.len() >= THREADS {
            windows(waiting.drain(..THREADS).collect(), &at, &done);
        }
    }
    windows(waiting, &at, &done);
    let done = done.lock().unwrap();
    println!(
        "{} items read, {} threads drawn in {} rows, {} took over five seconds",
        done.items, done.threads, done.rows, done.slow
    );
    for (place, times) in &done.failed {
        println!("failed {times} times at {place}");
    }
}

/// `threads`, each with its number, read and drawn in one window, and in another from the next one
/// on after one that fails. The file `at` holds the number of the one it is at.
fn windows(threads: Vec<(usize, Vec<Item>)>, at: &str, done: &Arc<Mutex<Done>>) {
    let left = Arc::new(Mutex::new(VecDeque::from(threads)));
    while !left.lock().unwrap().is_empty() {
        let (next, counts, at) = (left.clone(), done.clone(), at.to_string());
        let window = std::thread::Builder::new()
            // What a window's thread has.
            .stack_size(8 << 20)
            .spawn(move || {
                run(async move |cx| {
                    let trek = open(cx);
                    // Never the real `gh`.
                    let gone = std::path::PathBuf::from("/no/such/gh");
                    trek.update(cx, |ws, _| ws.pr_checks.set_gh_path(Some(gone)));
                    loop {
                        let Some((n, items)) = next.lock().unwrap().pop_front() else {
                            break;
                        };
                        std::fs::write(&at, n.to_string()).unwrap();
                        let began = Instant::now();
                        items.iter().for_each(read);
                        let rows = draw(&trek, cx, &items);
                        let mut c = counts.lock().unwrap();
                        c.items += items.len();
                        c.threads += 1;
                        c.rows += rows;
                        c.slow += usize::from(began.elapsed() > Duration::from_secs(5));
                    }
                })
            })
            .unwrap();
        if window.join().is_err() {
            let mut c = done.lock().unwrap_or_else(|e| e.into_inner());
            let place = c.last.clone();
            *c.failed.entry(place).or_default() += 1;
        }
    }
}
