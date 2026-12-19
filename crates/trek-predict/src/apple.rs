//! Apple's on-device model (Foundation Models, macOS 26 and later), through a helper process
//! (helper/main.swift): the framework has no interface but Swift's. One helper runs at a time;
//! this starts it, sends it one request a line and hands each answer to whoever waits for it.
//!
//! It's bundled in Trek.app; a build from source compiles it once into Trek's data folder with
//! the Swift compiler of Xcode or the Command Line Tools. It is compiled for the oldest macOS
//! Trek runs on against an SDK that has the framework, so the same helper starts everywhere and
//! says what it found ([`State`]).

/// Whether the model can run on this Mac, as the helper says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Ready,
    /// Apple Intelligence is switched off in System Settings.
    Off,
    /// Switched on, and the model isn't on the Mac yet.
    Downloading,
    /// This Mac can't run Apple Intelligence (an Intel Mac).
    Ineligible,
    /// macOS older than 26.
    Old,
    /// No helper, or one compiled against an SDK without the framework.
    Missing,
    /// Not available, for a reason macOS doesn't give.
    Unavailable,
}

impl State {
    /// The helper's word for it (`{"event":"status","state":…}`).
    pub fn parse(word: &str) -> State {
        match word {
            "ready" => State::Ready,
            "off" => State::Off,
            "downloading" => State::Downloading,
            "ineligible" => State::Ineligible,
            "old" => State::Old,
            "none" => State::Missing,
            _ => State::Unavailable,
        }
    }

    /// The state in a status line the helper printed.
    pub fn from_line(line: &str) -> Option<State> {
        let v: serde_json::Value = serde_json::from_str(line.trim()).ok()?;
        (v["event"] == "status").then(|| State::parse(v["state"].as_str().unwrap_or_default()))
    }

    /// Why the model can't run, in words for Settings. `None` when it can.
    pub fn why(self) -> Option<&'static str> {
        match self {
            State::Ready => None,
            State::Off => Some(
                "Apple Intelligence is off: turn it on in System Settings › Apple Intelligence & Siri.",
            ),
            State::Downloading => Some(
                "Apple's on-device model is still downloading, and predictions start when it's done.",
            ),
            State::Ineligible => Some("This Mac can't run Apple's on-device model."),
            State::Old => Some("Apple's on-device model needs macOS 26 or later."),
            State::Missing | State::Unavailable => Some("Apple's on-device model isn't available."),
        }
    }
}

#[cfg(target_os = "macos")]
pub use mac::*;

#[cfg(target_os = "macos")]
mod mac {
    use super::State;
    use crate::{Asked, Failure, Predict, Predicted};
    use std::path::{Path, PathBuf};
    use std::process::Stdio;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    use tokio::sync::oneshot;

    pub const SOURCE: &str = include_str!("../helper/main.swift");
    /// The bundled helper's name, next to Trek's executable.
    pub const BUNDLED: &str = "trek-predict-helper";
    /// The framework, under an SDK's root.
    const FRAMEWORK: &str = "System/Library/Frameworks/FoundationModels.framework";
    /// How long one answer may take. A sentence takes a second or two; past this the model is
    /// stuck or the Mac is, and the text it was for has been typed over anyway.
    const ANSWER_WAIT: Duration = Duration::from_secs(20);

    /// The helper: bundled next to `exe_dir`'s executable, else built into `bin_dir` once (needs
    /// a Swift compiler; about 10 s). Blocking: call off the UI thread.
    pub fn ensure(exe_dir: Option<&Path>, bin_dir: &Path) -> Result<PathBuf, String> {
        if let Some(bundled) = exe_dir.map(|d| d.join(BUNDLED)).filter(|p| p.exists()) {
            return Ok(bundled);
        }
        let stamp = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            SOURCE.hash(&mut h);
            h.finish()
        };
        let out = bin_dir.join(format!("{BUNDLED}-{stamp:016x}"));
        if out.exists() {
            return Ok(out);
        }
        let _ = std::fs::create_dir_all(bin_dir);
        build(&out)?;
        if let Ok(entries) = std::fs::read_dir(bin_dir) {
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if name.starts_with(&format!("{BUNDLED}-")) && e.path() != out {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
        Ok(out)
    }

    /// What the helper is compiled for: the architecture of the program compiling it and the
    /// oldest macOS Trek runs on (as `trek_phone::helper` does). The framework is newer than
    /// that, so the linker links it weakly and the helper still starts where it's missing.
    fn swift_target() -> String {
        let arch = if cfg!(target_arch = "x86_64") {
            "x86_64"
        } else {
            "arm64"
        };
        format!("{arch}-apple-macos13.0")
    }

    /// Xcode's developer folder to compile with: `None` for the selected one when its macOS SDK
    /// has the framework (or when no Xcode here has), else the newest Xcode in /Applications
    /// whose SDK has it. A machine's selected Xcode can be older than the framework (GitHub's
    /// macOS 15 runners select Xcode 16) with a newer one installed beside it.
    pub fn developer_dir() -> Option<PathBuf> {
        let selected = trek_core::procs::command("/usr/bin/xcrun")
            .args(["--sdk", "macosx", "--show-sdk-path"])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| PathBuf::from(String::from_utf8_lossy(&o.stdout).trim()));
        if selected.is_some_and(|sdk| sdk.join(FRAMEWORK).exists()) {
            return None;
        }
        newest_with_model(Path::new("/Applications"))
    }

    /// The developer folder of the newest `Xcode*.app` in `apps` whose macOS SDK has the
    /// framework, going by the version in the app's name (`Xcode_26.2.app`).
    fn newest_with_model(apps: &Path) -> Option<PathBuf> {
        let mut found: Vec<(Vec<u32>, PathBuf)> = std::fs::read_dir(apps)
            .ok()?
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().to_string();
                if !name.starts_with("Xcode") || !name.ends_with(".app") {
                    return None;
                }
                let developer = e.path().join("Contents/Developer");
                let sdk = developer.join("Platforms/MacOSX.platform/Developer/SDKs/MacOSX.sdk");
                sdk.join(FRAMEWORK)
                    .exists()
                    .then(|| (version_in(&name), developer))
            })
            .collect();
        found.sort();
        found.pop().map(|(_, developer)| developer)
    }

    /// The numbers in an app's name, for ordering: `Xcode_26.0.1.app` is `[26, 0, 1]`.
    fn version_in(name: &str) -> Vec<u32> {
        name.split(|c: char| !c.is_ascii_digit())
            .filter_map(|n| n.parse().ok())
            .collect()
    }

    /// Compile the helper to `out` (also what bundling does).
    pub fn build(out: &Path) -> Result<(), String> {
        let tmp = std::env::temp_dir().join(format!("trek-predict-build-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
        std::fs::write(tmp.join("main.swift"), SOURCE).map_err(|e| e.to_string())?;
        let mut swiftc = trek_core::procs::command("/usr/bin/xcrun");
        if let Some(developer) = developer_dir() {
            swiftc.env("DEVELOPER_DIR", developer);
        }
        let result = swiftc
            .args([
                "--sdk",
                "macosx",
                "swiftc",
                "-O",
                "-suppress-warnings",
                "-target",
            ])
            .arg(swift_target())
            .arg(tmp.join("main.swift"))
            .arg("-o")
            .arg(out)
            .output()
            .map_err(|e| format!("Couldn't run the Swift compiler: {e}"));
        let _ = std::fs::remove_dir_all(&tmp);
        let result = result?;
        if result.status.success() {
            return Ok(());
        }
        let err = String::from_utf8_lossy(&result.stderr);
        let line = err
            .lines()
            .find(|l| l.contains("error:"))
            .unwrap_or("swiftc failed (install the Command Line Tools: xcode-select --install)")
            .trim()
            .to_string();
        Err(format!("Couldn't build the prediction helper: {line}"))
    }

    /// `build`, for the app bundle: refuses a helper compiled without the model's framework
    /// (an SDK older than macOS 26), which would start and say the model isn't there on every
    /// Mac it was shipped to. Left out of the bundle instead, Trek builds it on first use.
    pub fn build_with_model(out: &Path) -> Result<(), String> {
        build(out)?;
        if probe(out) == State::Missing {
            let _ = std::fs::remove_file(out);
            return Err(
                "The macOS SDK here has no FoundationModels framework (Xcode 26 or later has it), so the helper would never find Apple's on-device model."
                    .to_string(),
            );
        }
        Ok(())
    }

    /// Ask `helper` whether the model can run here (`--probe`). Blocking, a moment.
    pub fn probe(helper: &Path) -> State {
        let Ok(mut child) = trek_core::procs::command(helper)
            .arg("--probe")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        else {
            return State::Missing;
        };
        // It answers at once; one that doesn't is ended rather than waited on for ever.
        let started = std::time::Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if started.elapsed() < Duration::from_secs(10) => {
                    std::thread::sleep(Duration::from_millis(20))
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return State::Unavailable;
                }
            }
        }
        let mut out = String::new();
        if let Some(mut stdout) = child.stdout.take() {
            use std::io::Read as _;
            let _ = stdout.read_to_string(&mut out);
        }
        out.lines()
            .find_map(State::from_line)
            .unwrap_or(State::Unavailable)
    }

    type Waiting = Arc<Mutex<Option<(u64, oneshot::Sender<Result<String, Failure>>)>>>;

    /// The running helper.
    struct Link {
        child: tokio::process::Child,
        stdin: tokio::process::ChildStdin,
        /// Who waits for the request in flight. The helper answers one at a time: a new request
        /// cancels the one before it, whose waiter is let go here.
        waiting: Waiting,
    }

    impl Link {
        fn start(helper: &Path) -> Result<Link, Failure> {
            let mut child = trek_core::procs::async_command(helper)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .kill_on_drop(true)
                .spawn()
                .map_err(|e| Failure::Unavailable(format!("the prediction helper: {e}")))?;
            let stdin = child
                .stdin
                .take()
                .ok_or(Failure::Other("no stdin".into()))?;
            let stdout = child
                .stdout
                .take()
                .ok_or(Failure::Other("no stdout".into()))?;
            let waiting: Waiting = Arc::default();
            let waiters = waiting.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(stdout).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    let Some((id, answer)) = parse_answer(&line) else {
                        continue;
                    };
                    let mut waiting = waiters.lock().unwrap();
                    if waiting.as_ref().is_some_and(|(w, _)| *w == id)
                        && let Some((_, tx)) = waiting.take()
                    {
                        let _ = tx.send(answer);
                    }
                }
                // The helper is gone: whoever waits is told so. Not by dropping their sender:
                // that is how a newer request lets an older one go, which may be asked again.
                if let Some((_, tx)) = waiters.lock().unwrap().take() {
                    let _ = tx.send(Err(Failure::Unavailable(
                        "the prediction helper ended".into(),
                    )));
                }
            });
            Ok(Link {
                child,
                stdin,
                waiting,
            })
        }

        fn ended(&mut self) -> bool {
            !matches!(self.child.try_wait(), Ok(None))
        }

        async fn send(&mut self, line: &str) -> std::io::Result<()> {
            self.stdin.write_all(line.as_bytes()).await?;
            self.stdin.write_all(b"\n").await?;
            self.stdin.flush().await
        }
    }

    /// An answer line from the helper: the request's id and its text, or why there is none.
    pub(super) fn parse_answer(line: &str) -> Option<(u64, Result<String, Failure>)> {
        let v: serde_json::Value = serde_json::from_str(line.trim()).ok()?;
        let id = v["id"].as_u64()?;
        match v["event"].as_str()? {
            "text" => Some((id, Ok(v["text"].as_str().unwrap_or_default().to_string()))),
            "error" => {
                let message = v["message"].as_str().unwrap_or_default().to_string();
                Some((
                    id,
                    Err(match v["kind"].as_str().unwrap_or_default() {
                        "cancelled" => Failure::Cancelled,
                        "refused" => Failure::Refused,
                        _ => Failure::Other(message),
                    }),
                ))
            }
            _ => None,
        }
    }

    /// The line that asks the helper for `asked`.
    pub(super) fn request_line(id: u64, asked: &Asked) -> String {
        serde_json::json!({
            "id": id,
            "instructions": asked.instructions,
            "prompt": asked.prompt,
            "max_tokens": asked.max_tokens,
        })
        .to_string()
    }

    /// Apple's on-device model, through the helper at `helper`. The helper starts with the
    /// first request and is started again if it has gone (it leaves by itself after two
    /// minutes with nothing asked).
    pub struct Apple {
        helper: PathBuf,
        link: Arc<tokio::sync::Mutex<Option<Link>>>,
    }

    impl Apple {
        pub fn new(helper: PathBuf) -> Self {
            Self {
                helper,
                link: Arc::default(),
            }
        }
    }

    /// Tells the helper to stop when the one who asked stops waiting (the future is dropped) and
    /// nothing newer has been asked since.
    struct GiveUp {
        link: Arc<tokio::sync::Mutex<Option<Link>>>,
        id: u64,
        answered: bool,
    }

    impl Drop for GiveUp {
        fn drop(&mut self) {
            if self.answered {
                return;
            }
            let (link, id) = (self.link.clone(), self.id);
            let Ok(runtime) = tokio::runtime::Handle::try_current() else {
                return;
            };
            runtime.spawn(async move {
                let mut link = link.lock().await;
                let Some(l) = link.as_mut() else { return };
                let ours = {
                    let mut waiting = l.waiting.lock().unwrap();
                    let ours = waiting.as_ref().is_some_and(|(w, _)| *w == id);
                    if ours {
                        waiting.take();
                    }
                    ours
                };
                if ours {
                    let _ = l.send(r#"{"cancel":true}"#).await;
                }
            });
        }
    }

    impl Predict for Apple {
        fn predict(&self, asked: Asked) -> Predicted {
            static NEXT: AtomicU64 = AtomicU64::new(1);
            let (helper, link) = (self.helper.clone(), self.link.clone());
            Box::pin(async move {
                let id = NEXT.fetch_add(1, Ordering::Relaxed);
                let (tx, mut rx) = oneshot::channel();
                {
                    let mut guard = link.lock().await;
                    if guard.as_mut().is_none_or(|l| l.ended()) {
                        *guard = Some(Link::start(&helper)?);
                    }
                    let l = guard.as_mut().expect("just started");
                    // Whoever waited for the request before this one is let go: the helper
                    // cancels theirs as it takes this.
                    *l.waiting.lock().unwrap() = Some((id, tx));
                    let line = request_line(id, &asked);
                    if l.send(&line).await.is_err() {
                        // It ended as this was written (it leaves after two quiet minutes):
                        // once more, to a new one.
                        let (tx, again) = oneshot::channel();
                        rx = again;
                        let mut l = Link::start(&helper)?;
                        *l.waiting.lock().unwrap() = Some((id, tx));
                        let sent = l.send(&line).await;
                        *guard = sent.is_ok().then_some(l);
                        if let Err(e) = sent {
                            return Err(Failure::Other(format!("the prediction helper: {e}")));
                        }
                    }
                }
                let mut give_up = GiveUp {
                    link,
                    id,
                    answered: false,
                };
                match tokio::time::timeout(ANSWER_WAIT, rx).await {
                    Ok(Ok(answer)) => {
                        give_up.answered = true;
                        answer
                    }
                    // Its sender dropped: a newer request took its place.
                    Ok(Err(_)) => {
                        give_up.answered = true;
                        Err(Failure::Cancelled)
                    }
                    Err(_) => Err(Failure::Other("the on-device model took too long".into())),
                }
            })
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// A Dock icon of its own would follow from AppKit or a Process Manager call; the helper
        /// is Foundation and the model's framework alone, and opens no connection of its own.
        #[test]
        fn the_helper_is_foundation_and_the_model_alone() {
            let imports: Vec<&str> = SOURCE
                .lines()
                .map(str::trim)
                .filter(|l| l.starts_with("import "))
                .collect();
            assert_eq!(imports, ["import Foundation", "import FoundationModels"]);
            for network in ["URLSession", "NWConnection", "CFSocket", "URLRequest"] {
                assert!(!SOURCE.contains(network), "{network}");
            }
            // No case of the framework's error types by name: they differ by SDK.
            assert!(!SOURCE.contains("GenerationError."));
        }

        #[test]
        fn the_helper_is_compiled_for_this_builds_architecture_and_trek_s_oldest_macos() {
            let target = swift_target();
            assert!(target.ends_with("-apple-macos13.0"), "{target}");
            assert_eq!(
                target.starts_with("arm64-"),
                cfg!(target_arch = "aarch64"),
                "{target}"
            );
        }

        #[test]
        fn the_newest_xcode_with_the_framework_is_the_one_compiled_with() {
            let apps =
                std::env::temp_dir().join(format!("trek-predict-apps-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&apps);
            let sdk = |app: &str| {
                apps.join(app)
                    .join("Contents/Developer/Platforms/MacOSX.platform/Developer/SDKs/MacOSX.sdk")
            };
            // Xcode 16's SDK has no such framework; two newer ones have; a stray app has too.
            std::fs::create_dir_all(sdk("Xcode_16.4.app").join("System/Library/Frameworks"))
                .unwrap();
            for app in ["Xcode_26.0.1.app", "Xcode_26.2.app", "Other_99.app"] {
                std::fs::create_dir_all(sdk(app).join(FRAMEWORK)).unwrap();
            }
            assert_eq!(
                newest_with_model(&apps),
                Some(apps.join("Xcode_26.2.app/Contents/Developer"))
            );
            std::fs::remove_dir_all(apps.join("Xcode_26.2.app")).unwrap();
            std::fs::remove_dir_all(apps.join("Xcode_26.0.1.app")).unwrap();
            assert_eq!(newest_with_model(&apps), None);
            let _ = std::fs::remove_dir_all(&apps);
            assert_eq!(version_in("Xcode_26.0.1.app"), [26, 0, 1]);
            assert!(version_in("Xcode_26.2.app") > version_in("Xcode_26.0.1.app"));
            assert!(version_in("Xcode_26.2.app") > version_in("Xcode.app"));
        }

        #[test]
        fn lines_to_and_from_the_helper() {
            let asked = Asked {
                instructions: "Be brief.".into(),
                prompt: "Line one\nline \"two\"".into(),
                max_tokens: 40,
            };
            let line = request_line(7, &asked);
            assert!(!line.contains('\n'), "one request, one line: {line}");
            let v: serde_json::Value = serde_json::from_str(&line).unwrap();
            assert_eq!(v["id"], 7);
            assert_eq!(v["prompt"], "Line one\nline \"two\"");
            assert_eq!(v["max_tokens"], 40);

            assert_eq!(
                parse_answer(r#"{"event":"text","id":7,"text":"yes, push it"}"#),
                Some((7, Ok("yes, push it".into())))
            );
            assert_eq!(
                parse_answer(r#"{"event":"error","id":8,"kind":"cancelled","message":""}"#),
                Some((8, Err(Failure::Cancelled)))
            );
            assert_eq!(
                parse_answer(r#"{"event":"error","id":9,"kind":"refused","message":"no"}"#),
                Some((9, Err(Failure::Refused)))
            );
            assert_eq!(parse_answer(r#"{"event":"status","state":"ready"}"#), None);
            assert_eq!(parse_answer("not json"), None);
        }

        /// A stand-in helper: a shell script that takes requests as `script` says.
        fn helper_that(name: &str, script: &str) -> PathBuf {
            use std::os::unix::fs::PermissionsExt as _;
            let path =
                std::env::temp_dir().join(format!("trek-predict-{name}-{}.sh", std::process::id()));
            std::fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            path
        }

        fn asked() -> Asked {
            Asked {
                instructions: "Be brief.".into(),
                prompt: "Unfinished message: run the\nFinished message:".into(),
                max_tokens: 40,
            }
        }

        /// The helper answers one request at a time, so a newer one lets the one before it go.
        /// That older one hears it was cancelled (it may be asked again); a helper that ends
        /// without an answer is something else, and asking it again would only start it again.
        #[tokio::test]
        async fn a_newer_request_cancels_the_older_and_a_helper_that_ends_is_unavailable() {
            let quiet = helper_that("quiet", "while read line; do :; done");
            let model = Arc::new(Apple::new(quiet.clone()));
            let first = tokio::spawn(model.predict(asked()));
            // The first is with the helper before the second is written.
            tokio::time::sleep(Duration::from_millis(300)).await;
            let second = tokio::spawn(model.predict(asked()));
            assert_eq!(first.await.unwrap(), Err(Failure::Cancelled));
            second.abort();
            let _ = std::fs::remove_file(&quiet);

            let leaves = helper_that("leaves", "read line");
            let answer = Apple::new(leaves.clone()).predict(asked()).await;
            let _ = std::fs::remove_file(&leaves);
            assert!(matches!(answer, Err(Failure::Unavailable(_))), "{answer:?}");
        }

        /// The helper compiles with the Swift compiler on this machine, against an SDK that has
        /// the model's framework, and says whether the model can run here. On a macOS older than
        /// the framework (CI's runners) that same helper must still start and say `old`: it is
        /// what an older Mac gets in Trek.app. Skipped where there's no Swift compiler at all.
        #[test]
        fn the_helper_builds_with_the_model_and_starts_on_any_macos() {
            if trek_core::procs::command("/usr/bin/xcrun")
                .args(["--find", "swiftc"])
                .output()
                .map_or(true, |o| !o.status.success())
            {
                eprintln!("no Swift compiler here: skipped");
                return;
            }
            let out =
                std::env::temp_dir().join(format!("trek-predict-test-{}", std::process::id()));
            build(&out).expect("builds");
            let state = probe(&out);
            let _ = std::fs::remove_file(&out);
            eprintln!(
                "developer dir: {:?}; the model here: {state:?}",
                developer_dir()
            );
            // Never `Missing`: that is a helper compiled without the framework, which could run
            // the model nowhere. Releases are bundled on the same image as CI.
            assert_ne!(
                state,
                State::Missing,
                "compiled against an SDK without FoundationModels"
            );
            assert_ne!(state, State::Unavailable, "the helper didn't answer");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_state_but_ready_says_why_in_words() {
        assert_eq!(
            State::from_line(r#"{"event":"status","state":"ready"}"#),
            Some(State::Ready)
        );
        assert_eq!(State::Ready.why(), None);
        for (word, state) in [
            ("off", State::Off),
            ("downloading", State::Downloading),
            ("ineligible", State::Ineligible),
            ("old", State::Old),
            ("none", State::Missing),
            ("unavailable", State::Unavailable),
            ("something new", State::Unavailable),
        ] {
            assert_eq!(State::parse(word), state);
            let why = state.why().expect("a reason");
            assert!(why.ends_with('.'), "{why}");
        }
        assert_eq!(
            State::from_line(r#"{"event":"text","id":1,"text":"x"}"#),
            None
        );
        assert_eq!(State::from_line(""), None);
    }
}
