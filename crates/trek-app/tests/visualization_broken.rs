//! A finished `trek-viz` block always draws, whatever is wrong with it: the cases every reader
//! shares and a spread of the slips that can be made in a good block, drawn in a phone's width and
//! in a wide window, inside it and no taller than a card should be.
//!
//! `TREK_VIZ_EVERY=1` draws every slip instead of the spread.

mod common;

use common::{Trek, open, run};
use gpui_kit::{TestAppContext, px, size};
use serde_json::{Value, json};
use trek_agents::AgentEvent;

/// Blocks in one answer: a frame draws them all.
const TOGETHER: usize = 6;
/// The window is tall enough for that many of the tallest cards.
const TALL: f32 = 40_000.;
/// The tallest a card may be: a long table or outline, with its header.
const TALLEST: f32 = 4200.;

/// Draws `blocks`, each the body of a fence; what's wrong if one isn't a card inside the window.
fn draw(trek: &Trek, cx: &mut TestAppContext, width: f32, blocks: &[String]) -> Vec<String> {
    let answer: String = blocks
        .iter()
        .map(|block| format!("```trek-viz\n{block}\n```\n\n"))
        .collect();
    let id = trek.quiet_thread(cx);
    let events = vec![
        AgentEvent::TextDelta(answer.clone()),
        AgentEvent::TextDone(answer),
        AgentEvent::TurnComplete { error: None },
    ];
    trek.update(cx, |ws, cx| ws.apply_events(&id, events, cx));
    // A second frame: the first measures the column.
    trek.render(cx);
    trek.render(cx);
    cx.run_until_parked();
    let cards: Vec<_> = trek.window(cx, |window, _| {
        gpui_kit::base::test_support::snapshots(window)
            .into_iter()
            .filter(|s| matches!(s.path().last(), Some(gpui_kit::ElementId::Name(n)) if n.starts_with("trek-viz-") && n["trek-viz-".len()..].bytes().all(|b| b.is_ascii_digit())))
            .map(|s| s.bounds())
            .collect()
    });
    let said = |block: &String| block.chars().take(900).collect::<String>();
    if cards.len() != blocks.len() {
        let all: Vec<_> = blocks.iter().map(said).collect();
        return vec![format!("{width} px, {} cards: {all:#?}", cards.len())];
    }
    cards
        .iter()
        .zip(blocks)
        .filter(|(card, _)| {
            card.left() < px(0.)
                || card.right() > px(width)
                || card.size.height <= px(30.)
                || card.size.height >= px(TALLEST)
        })
        .map(|(card, block)| format!("{width} px, {card:?}: {}", said(block)))
        .collect()
}

fn draw_all(blocks: &[String]) {
    run(async |cx| {
        let trek = open(cx);
        let mut wrong = Vec::new();
        // A card a phone's width (the sidebar takes the rest), and one as wide as they come.
        for width in [620., 1440.] {
            cx.simulate_window_resize(trek.window, size(px(width), px(TALL)));
            for some in blocks.chunks(TOGETHER) {
                wrong.extend(draw(&trek, cx, width, some));
            }
        }
        let first: Vec<_> = wrong.iter().take(8).collect();
        assert!(wrong.is_empty(), "{} wrong: {first:#?}", wrong.len());
    });
}

#[test]
fn every_shared_case_draws_narrow_and_wide() {
    let cases: Vec<Value> =
        serde_json::from_str(include_str!("../../trek-core/fixtures/viz-broken.json")).unwrap();
    let blocks: Vec<String> = cases
        .iter()
        .map(|case| case["block"].as_str().unwrap().to_string())
        // A fence inside the block is the Markdown's to read, not this test's.
        .filter(|block| !block.contains("```"))
        .collect();
    assert!(blocks.len() > 75, "{}", blocks.len());
    draw_all(&blocks);
}

/// Values down to the smallest there is, alone and beside large ones, in each type that draws them.
#[test]
fn numbers_of_every_size_draw() {
    let sizes: [&[f64]; 11] = [
        &[1e-300, 2e-300],
        &[5e-324],
        &[1e-323, 2e-323],
        &[0., 0.],
        &[1e-300, 1e15],
        &[1e300, 1e-300],
        &[-5e-324, -2e-323],
        &[-1e-300, 1e-300],
        &[-2e-323, 1e-323],
        &[-1e15, -1e-300],
        &[100., 100.00000000000003],
    ];
    let mut blocks = Vec::new();
    for values in sizes {
        let named = |key: &str| -> Value {
            let one = |(i, v): (usize, &f64)| json!({ "label": format!("p{i}"), key: v });
            values.iter().enumerate().map(one).collect()
        };
        let names: Vec<String> = (0..values.len()).map(|i| format!("x{i}")).collect();
        let events: Vec<Value> = values
            .iter()
            .map(|v| json!({ "label": "e", "start": v.min(0.), "end": v.max(0.) }))
            .collect();
        for body in [
            json!({ "type": "bar", "bars": named("value") }),
            json!({ "type": "line", "x_labels": names, "series": [{ "label": "s", "values": values }] }),
            json!({ "type": "donut", "parts": named("value") }),
            json!({ "type": "treemap", "items": named("weight") }),
            json!({ "type": "heatmap", "x_labels": names, "y_labels": ["y"], "values": [values] }),
            json!({ "type": "stats", "tiles": [{ "label": "t", "value": "1", "trend": values }] }),
            json!({ "type": "timeline", "events": events }),
        ] {
            let mut block = json!({ "version": 1, "title": "T", "summary": "S" });
            let fields = body.as_object().unwrap().clone();
            block.as_object_mut().unwrap().extend(fields);
            blocks.push(block.to_string());
        }
    }
    draw_all(&blocks);
}

#[test]
fn slips_in_good_blocks_draw_narrow_and_wide() {
    let mut slips = Vec::new();
    for (_, answer) in trek_agents::mock::VIZ_GALLERY {
        let block = &answer[answer.find('{').unwrap()..=answer.rfind('}').unwrap()];
        for (at, _) in block.char_indices() {
            slips.push(block[..at].to_string());
            let next = at + block[at..].chars().next().unwrap().len_utf8();
            slips.push(format!("{}{}", &block[..at], &block[next..]));
        }
        each_value(&serde_json::from_str(block).unwrap(), &mut slips);
    }
    let every = std::env::var("TREK_VIZ_EVERY")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(7);
    let some: Vec<String> = slips.into_iter().step_by(every).collect();
    assert!(some.len() > 1500, "{}", some.len());
    draw_all(&some);
}

/// `root` with each of its values removed, emptied, retyped, repeated or oversized.
fn each_value(root: &Value, out: &mut Vec<String>) {
    fn walk(node: &Value, path: String, all: &mut Vec<String>) {
        match node {
            Value::Object(map) => {
                for (key, node) in map {
                    walk(node, format!("{path}/{key}"), all);
                }
            }
            Value::Array(list) => {
                for (i, node) in list.iter().enumerate() {
                    walk(node, format!("{path}/{i}"), all);
                }
            }
            _ => {}
        }
        if !path.is_empty() {
            all.push(path);
        }
    }
    let mut paths = Vec::new();
    walk(root, String::new(), &mut paths);
    let values = [
        json!(null),
        json!(""),
        json!("a long word ".repeat(400)),
        json!("x".repeat(3000)),
        json!("12%"),
        json!(0),
        json!(-7),
        json!(1e300),
        json!([]),
        json!({ "a": { "b": [1, "c"] } }),
        json!((0..300).collect::<Vec<u32>>()),
    ];
    for path in paths {
        let (parent, key) = path.rsplit_once('/').unwrap();
        for value in &values {
            let mut copy = root.clone();
            *copy.pointer_mut(&path).unwrap() = value.clone();
            out.push(copy.to_string());
        }
        for times in [0, 2, 200] {
            let mut copy = root.clone();
            match copy.pointer_mut(parent).unwrap() {
                Value::Object(map) if times == 0 => {
                    map.remove(key);
                }
                Value::Array(list) => {
                    let at = key.parse().unwrap();
                    let item = list.remove(at);
                    list.splice(at..at, std::iter::repeat_n(item, times));
                }
                _ => continue,
            }
            out.push(copy.to_string());
        }
    }
}
