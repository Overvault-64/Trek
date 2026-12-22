//! Replays recorded cases through a predictor and writes what it suggested, for scoring offline.
//!
//!   cargo run -p trek-predict --example predict_eval -- <cases.jsonl> <out.jsonl> [limit]
//!
//! A case is one JSON object a line: `{"id":…,"turns":[{"user":true,"text":"…"}],"typed":"…"}`.
//! Each goes through `trek_predict::suggest`, as the composer's does: the conversation's own
//! words first, else Apple's on-device model through the helper (built as Trek builds it, into
//! `TREK_PREDICT_BIN`, or a temporary folder), one request at a time. Out, a line a case: its id,
//! the suggestion (or null), whether the model was asked, its raw answer and how long it took.

#[cfg(target_os = "macos")]
#[tokio::main]
async fn main() {
    use std::io::{BufRead as _, Write as _};
    use trek_predict::{Request, Turn};

    let args: Vec<String> = std::env::args().collect();
    let (cases, out) = (&args[1], &args[2]);
    let limit: usize = args
        .get(3)
        .and_then(|n| n.parse().ok())
        .unwrap_or(usize::MAX);
    let bin = std::env::var_os("TREK_PREDICT_BIN")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("trek-predict-eval-bin"));
    let helper = trek_predict::apple::ensure(None, &bin).expect("the helper");
    let state = trek_predict::apple::probe(&helper);
    eprintln!("helper {}: {state:?}", helper.display());
    let model = Recording {
        inner: trek_predict::apple::Apple::new(helper),
        raw: Default::default(),
    };

    let mut out = std::io::BufWriter::new(std::fs::File::create(out).expect("out"));
    let file = std::io::BufReader::new(std::fs::File::open(cases).expect("cases"));
    for (n, line) in file.lines().enumerate() {
        if n >= limit {
            break;
        }
        let case: serde_json::Value = serde_json::from_str(&line.expect("line")).expect("json");
        let turns = case["turns"]
            .as_array()
            .map(|turns| {
                turns
                    .iter()
                    .map(|t| Turn {
                        user: t["user"].as_bool().unwrap_or_default(),
                        text: t["text"].as_str().unwrap_or_default().to_string(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let request = Request {
            turns,
            typed: case["typed"].as_str().unwrap_or_default().to_string(),
        };
        let started = std::time::Instant::now();
        let shown = trek_predict::suggest(&model, &request).await.ok().flatten();
        let ms = started.elapsed().as_millis() as u64;
        let raw = model.raw.lock().unwrap().take();
        let asked = raw.is_some();
        let row = serde_json::json!({
            "id": case["id"],
            "raw": raw,
            "asked": asked,
            "shown": shown,
            "ms": if asked { Some(ms) } else { None },
        });
        writeln!(out, "{row}").expect("write");
        out.flush().expect("flush");
        if n % 25 == 0 {
            eprintln!("{n}");
        }
    }
}

/// The model, keeping its last raw answer.
#[cfg(target_os = "macos")]
struct Recording {
    inner: trek_predict::apple::Apple,
    raw: std::sync::Arc<std::sync::Mutex<Option<String>>>,
}

#[cfg(target_os = "macos")]
impl trek_predict::Predict for Recording {
    fn predict(&self, asked: trek_predict::Asked) -> trek_predict::Predicted {
        let answer = self.inner.predict(asked);
        let raw = self.raw.clone();
        Box::pin(async move {
            let answer = answer.await;
            *raw.lock().unwrap() = Some(match &answer {
                Ok(text) => text.clone(),
                Err(e) => format!("<error: {e}>"),
            });
            answer
        })
    }
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("Apple's on-device model runs on a Mac only.");
}
