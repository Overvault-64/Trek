//! Trek's end of the local channel its agents' `trek-mcp orchestrate` servers call (see
//! `trek_ipc` for the protocol). One socket per Trek process, in a folder only the user can
//! enter (on Windows a named pipe only the user can open); a connection must come from the same
//! user, carry this process's token and name a session Trek started. Calls go to the workspace
//! (`Workspace::handle_call`) on the main thread; their answers come back here. Nothing that
//! passes through is logged.

use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt as _, AsyncReadExt as _, AsyncWriteExt as _};

/// How long a new connection has to say hello. Shorter in tests, so the one that waits it out
/// doesn't hold them up; not shorter than a loaded runner can take to get a thread running
/// (a client that stalls past it is dropped, and its test fails with "closed").
const HELLO_WITHIN: Duration = Duration::from_secs(if cfg!(any(test, feature = "test-support")) {
    3
} else {
    5
});
/// How long a caller has to take an answer that matters ([`Reply::DoneForSure`]): one that stays and
/// doesn't read is as good as gone.
const TAKEN_WITHIN: Duration = Duration::from_secs(if cfg!(any(test, feature = "test-support")) {
    3
} else {
    30
});
/// How long `delegate_task` with `wait` waits unless asked otherwise, and the bounds it may ask for.
pub const WAIT_DEFAULT: Duration = Duration::from_secs(600);
/// Shorter in tests, so a wait that runs out doesn't hold them up.
const WAIT_MIN: u64 = if cfg!(any(test, feature = "test-support")) {
    1
} else {
    10
};
const WAIT_MAX: u64 = 1800;

/// A tool call from an agent's session, for the workspace to answer.
pub struct Call {
    /// The thread whose agent made it.
    pub thread: String,
    pub method: String,
    pub params: Value,
    pub reply: async_channel::Sender<Reply>,
}

/// The workspace's answer to a `Call`.
#[derive(Debug, Clone, PartialEq)]
pub enum Reply {
    /// The caller waits for a sub-agent's answer (one it started, or asked for), for as long as given:
    /// another reply follows when it ends, unless the wait runs out first.
    Waiting(String, Duration),
    /// The same, for a thread an agent started (`read_thread` with `wait`): it finishes, or
    /// needs the user, or the wait runs out.
    WaitingOnThread(String, Duration),
    /// A person is being asked, who takes as long as they take: another reply follows when
    /// they've answered. A caller that leaves meanwhile is noticed (the sender sees it closed).
    WaitingOnPerson,
    Done(Result<Value, String>),
    /// [`Reply::Done`], where it matters that the caller got it: [`Reply::done_for_sure`].
    DoneForSure(Result<Value, String>, Written),
}

/// Says that an answer reached its caller, which said so. Dropped without a word, it didn't.
#[derive(Debug, Clone)]
pub struct Written(async_channel::Sender<()>);

impl Written {
    pub fn yes(&self) {
        let _ = self.0.try_send(());
    }
}

impl PartialEq for Written {
    fn eq(&self, other: &Self) -> bool {
        self.0.same_channel(&other.0)
    }
}

impl Reply {
    /// Answer by `reply`, and whether the caller got it: one may leave after the answer is on its
    /// way, or be there and never read it.
    pub async fn done_for_sure(
        reply: &async_channel::Sender<Reply>,
        answer: Result<Value, String>,
    ) -> bool {
        let (tx, written) = async_channel::bounded(1);
        if reply
            .try_send(Reply::DoneForSure(answer, Written(tx)))
            .is_err()
        {
            return false;
        }
        tokio::select! {
            said = written.recv() => said.is_ok(),
            // Nobody will read it any more, though it may just have been.
            _ = reply.closed() => written.try_recv().is_ok(),
        }
    }
}

/// Sessions Trek started, by key: the thread each belongs to (`None` for a session warmed up for
/// a thread that doesn't exist yet).
type Sessions = Arc<Mutex<HashMap<String, Option<String>>>>;

/// The threads whose agent has a message of the user's to read, each with how many more waits may
/// end for it. Waits on Trek end at once for them, and any begun before it's read: the message is
/// read only between an agent's steps. The count is for an agent that never says it has read it,
/// which mustn't find that it can't wait at all.
type Steered = Arc<tokio::sync::watch::Sender<HashMap<String, u32>>>;

/// How many waits one message may end.
const CUTS: u32 = 20;

/// Whether the user has written to `thread`, as it counts for a wait that now ends.
fn cut_for(steered: &Steered, thread: &str) -> bool {
    let mut cut = false;
    steered.send_if_modified(|w| {
        if let Some(left) = w.get_mut(thread).filter(|left| **left > 0) {
            *left -= 1;
            cut = true;
        }
        false
    });
    cut
}

/// Once the user has written to `thread` (at once, if they have already).
async fn user_wrote(steered: &Steered, thread: &str) {
    let mut seen = steered.subscribe();
    loop {
        let wrote = seen
            .wait_for(|w| w.get(thread).is_some_and(|left| *left > 0))
            .await
            .is_ok();
        if !wrote {
            std::future::pending::<()>().await;
        }
        // Another wait may have had the last of its cuts meanwhile, or it's been read.
        if cut_for(steered, thread) {
            return;
        }
    }
}

/// What a browser wait answers when the message ends it: the answer already on its way, if one
/// is (what it waited for, a refusal), else that it was cut. Closed, its worker ends the wait.
fn queued_or_cut(replies: &async_channel::Receiver<Reply>) -> Reply {
    replies.close();
    match replies.try_recv() {
        Ok(done @ (Reply::Done(_) | Reply::DoneForSure(..))) => done,
        _ => Reply::Done(Ok(json!({ "text": trek_ipc::WAIT_CUT }))),
    }
}

pub struct IpcServer {
    /// The socket's path, or the pipe's name on Windows.
    pub path: PathBuf,
    token: String,
    sessions: Sessions,
    steered: Steered,
    listener: tokio::task::JoinHandle<()>,
}

impl IpcServer {
    /// Listen in `dir` (or a shorter private folder when its path is too long for a socket). On
    /// Windows, on a named pipe of its own instead, which lives in no folder.
    pub fn start(dir: &Path) -> std::io::Result<(IpcServer, async_channel::Receiver<Call>)> {
        static N: AtomicUsize = AtomicUsize::new(0);
        let path = address(dir, N.fetch_add(1, Ordering::Relaxed))?;
        let token = trek_ipc::token()?;
        trek_core::session_secrets::remember(trek_ipc::ENV_TOKEN, &token);
        let sessions: Sessions = Default::default();
        let steered: Steered = Arc::new(tokio::sync::watch::channel(HashMap::new()).0);
        let (calls_tx, calls) = async_channel::unbounded();
        let rt = trek_core::runtime();
        let mut listener = {
            let _enter = rt.enter();
            trek_ipc::server::Listener::bind(&path)?
        };
        let (tok, sess) = (Arc::<str>::from(token.as_str()), sessions.clone());
        let wrote = steered.clone();
        let listener = rt.spawn(async move {
            loop {
                match listener.accept().await {
                    Ok(stream) => {
                        _ = tokio::spawn(serve(
                            stream,
                            tok.clone(),
                            sess.clone(),
                            calls_tx.clone(),
                            wrote.clone(),
                        ))
                    }
                    // Out of file descriptors, say: the error comes straight back, so pause
                    // rather than spin.
                    Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
                }
            }
        });
        Ok((
            IpcServer {
                path,
                token,
                sessions,
                steered,
                listener,
            },
            calls,
        ))
    }

    /// A key for a new agent session, for `thread` (or one to name later with `bind`).
    pub fn open_session(&self, thread: Option<&str>) -> String {
        let key = trek_ipc::token().unwrap_or_else(|_| uuid_like());
        self.sessions
            .lock()
            .unwrap()
            .insert(key.clone(), thread.map(str::to_string));
        key
    }

    /// The thread a warmed-up session turned out to be for.
    pub fn bind(&self, key: &str, thread: &str) {
        if let Some(t) = self.sessions.lock().unwrap().get_mut(key) {
            *t = Some(thread.to_string());
        }
    }

    /// The session ended: its key is no good any more.
    pub fn close_session(&self, key: &str) {
        self.sessions.lock().unwrap().remove(key);
    }

    /// Whether what `thread`'s agent waits for through Trek ends for a message of the user's.
    pub fn user_has_written(&self, thread: &str) -> bool {
        (self.steered.borrow().get(thread)).is_some_and(|left| *left > 0)
    }

    /// The user sent `thread` a message while its agent works, or (`false`) the agent has read all
    /// they sent: until then, what the agent waits for through Trek doesn't keep it.
    pub fn user_wrote(&self, thread: &str, unread: bool) {
        self.steered.send_if_modified(|w| match unread {
            true => {
                w.insert(thread.to_string(), CUTS);
                true
            }
            false => w.remove(thread).is_some(),
        });
    }

    /// What `trek-mcp orchestrate` needs, as environment variables for session `key`.
    pub fn env(&self, key: &str) -> Vec<(String, String)> {
        vec![
            (trek_ipc::ENV_SOCKET.into(), self.path.display().to_string()),
            (trek_ipc::ENV_TOKEN.into(), self.token.clone()),
            (trek_ipc::ENV_SESSION.into(), key.to_string()),
        ]
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn client(&self, key: &str) -> trek_ipc::Client {
        trek_ipc::Client {
            socket: self.path.clone(),
            token: self.token.clone(),
            session: key.to_string(),
        }
    }
}

impl Drop for IpcServer {
    fn drop(&mut self) {
        self.listener.abort();
        // A pipe goes by itself, with its last instance.
        #[cfg(unix)]
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Where server number `n` of this process listens: a socket in `dir` (once sockets left by
/// Trek processes that have gone are cleared out of it).
#[cfg(unix)]
fn address(dir: &Path, n: usize) -> std::io::Result<PathBuf> {
    let name = format!("trek-{}-{n}.sock", std::process::id());
    let dir = trek_ipc::socket_dir(dir, &name)?;
    sweep(&dir);
    Ok(dir.join(name))
}

/// Where server number `n` of this process listens: a pipe, named by `trek_ipc::pipe_name` (at
/// random in part, and with this process's id, which clients check).
#[cfg(windows)]
fn address(_dir: &Path, n: usize) -> std::io::Result<PathBuf> {
    trek_ipc::pipe_name(n)
}

/// A session key when the system's random source can't be read (it always can on macOS).
fn uuid_like() -> String {
    format!(
        "{:x}{:x}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    )
}

/// Remove sockets left by Trek processes that have gone (a crash leaves its socket behind).
/// Pipes need none of this: they go with their process.
#[cfg(unix)]
fn sweep(dir: &Path) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let Some(pid) = name
            .to_str()
            .and_then(|n| n.strip_prefix("trek-"))
            .and_then(|n| n.split('-').next())
            .and_then(|p| p.parse::<i32>().ok())
        else {
            continue;
        };
        // SAFETY: signal 0 only checks whether the process exists.
        if pid != std::process::id() as i32 && unsafe { libc::kill(pid, 0) } != 0 {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// How long a call may wait for a sub-agent: its `timeout_seconds` within bounds, for a
/// `delegate_task` or `task_result` that waits.
pub fn wait_for(params: &Value) -> Duration {
    params
        .get("timeout_seconds")
        .and_then(Value::as_u64)
        .map_or(WAIT_DEFAULT, |s| {
            Duration::from_secs(s.clamp(WAIT_MIN, WAIT_MAX))
        })
}

/// Read one frame, at most `MAX_FRAME` bytes. `Ok(None)` at the end of the stream.
async fn read_frame<R: tokio::io::AsyncBufRead + Unpin>(
    r: &mut R,
) -> std::io::Result<Option<String>> {
    let mut buf = Vec::new();
    let n = (&mut *r)
        .take(trek_ipc::MAX_FRAME as u64 + 1)
        .read_until(b'\n', &mut buf)
        .await?;
    if n == 0 {
        return Ok(None);
    }
    if buf.last() == Some(&b'\n') {
        buf.pop();
    } else if buf.len() > trek_ipc::MAX_FRAME {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "frame too long",
        ));
    }
    String::from_utf8(buf)
        .map(Some)
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidData, "frame isn't UTF-8"))
}

async fn write<W: tokio::io::AsyncWrite + Unpin>(w: &mut W, v: &Value) -> std::io::Result<()> {
    w.write_all(trek_ipc::encode(v).as_bytes()).await
}

/// Hands over an answer that has to arrive: whether its caller said it has it ([`trek_ipc::ack`])
/// within [`TAKEN_WITHIN`]. That it was written doesn't count: a socket takes a short answer
/// nobody reads, and a Windows pipe any.
async fn hand_over<R, W>(r: &mut R, w: &mut W, id: &Value, answer: Result<Value, String>) -> bool
where
    R: tokio::io::AsyncBufRead + Unpin,
    W: tokio::io::AsyncWrite + Unpin,
{
    let taken = async {
        let frame = trek_ipc::reply_to_acknowledge(id, answer);
        write(w, &frame).await.ok()?;
        let said: Value = serde_json::from_str(&read_frame(r).await.ok()??).ok()?;
        (said.get("ack") == Some(id)).then_some(())
    };
    matches!(
        tokio::time::timeout(TAKEN_WITHIN, taken).await,
        Ok(Some(()))
    )
}

/// One connection: the hello, then requests one at a time.
async fn serve(
    stream: trek_ipc::server::Stream,
    token: Arc<str>,
    sessions: Sessions,
    calls: async_channel::Sender<Call>,
    steered: Steered,
) {
    // Another user's process gets nothing, not even an error.
    if !trek_ipc::server::peer_is_me(&stream) {
        return;
    }
    let (rd, mut w) = tokio::io::split(stream);
    let mut r = tokio::io::BufReader::new(rd);
    let hello = match tokio::time::timeout(HELLO_WITHIN, read_frame(&mut r)).await {
        Ok(Ok(Some(line))) => serde_json::from_str::<Value>(&line).ok(),
        _ => return,
    };
    let session = match hello.as_ref().and_then(trek_ipc::parse_hello) {
        Some((trek_ipc::VERSION, t, s))
            if trek_ipc::same_secret(t, &token) && sessions.lock().unwrap().contains_key(s) =>
        {
            s.to_string()
        }
        Some((trek_ipc::VERSION, t, _)) if trek_ipc::same_secret(t, &token) => {
            let _ = write(&mut w, &json!({ "error": "Trek doesn't know this agent session (it may have ended). Start a new message to get a fresh one." })).await;
            return;
        }
        Some((trek_ipc::VERSION, _, _)) => {
            let _ = write(
                &mut w,
                &json!({ "error": "Trek refused the connection: wrong token." }),
            )
            .await;
            return;
        }
        Some((v, _, _)) => {
            let _ = write(&mut w, &json!({ "error": format!("This trek-mcp speaks version {v} of Trek's protocol; this Trek speaks {}.", trek_ipc::VERSION) })).await;
            return;
        }
        None => {
            let _ = write(&mut w, &json!({ "error": "Expected a hello first." })).await;
            return;
        }
    };
    if write(&mut w, &json!({ "ok": true })).await.is_err() {
        return;
    }
    loop {
        let line = match read_frame(&mut r).await {
            Ok(Some(line)) => line,
            Ok(None) => return,
            Err(e) => {
                let _ = write(
                    &mut w,
                    &trek_ipc::reply(&Value::Null, Err(format!("Bad request: {e}"))),
                )
                .await;
                return;
            }
        };
        let Ok(req) = serde_json::from_str::<Value>(&line) else {
            let _ = write(
                &mut w,
                &trek_ipc::reply(&Value::Null, Err("Bad request: not JSON".into())),
            )
            .await;
            continue;
        };
        let id = req.get("id").cloned().unwrap_or(Value::Null);
        let (Some(method), params) = (
            req.get("method").and_then(Value::as_str),
            req.get("params").cloned().unwrap_or_else(|| json!({})),
        ) else {
            let _ = write(
                &mut w,
                &trek_ipc::reply(&id, Err("Bad request: no method".into())),
            )
            .await;
            continue;
        };
        let thread = sessions.lock().unwrap().get(&session).cloned();
        // A server of the user's is the same in every thread, so a session that isn't in one
        // yet (warmed up for a draft, its agent listing its tools as it starts) may ask.
        let thread = match thread {
            Some(None) if trek_ipc::remote::is_method(method) => Some(Some(String::new())),
            known => known,
        };
        let Some(Some(thread)) = thread else {
            let message = match thread {
                Some(None) => "This session isn't part of a thread yet. Try again in a moment.",
                _ => "Trek doesn't know this agent session any more.",
            };
            let _ = write(&mut w, &trek_ipc::reply(&id, Err(message.into()))).await;
            continue;
        };
        if method == trek_ipc::USER_WROTE {
            let wrote = json!({ "wrote": cut_for(&steered, &thread) });
            if write(&mut w, &trek_ipc::reply(&id, Ok(wrote)))
                .await
                .is_err()
            {
                return;
            }
            continue;
        }
        let (reply, replies) = async_channel::unbounded();
        if calls
            .send(Call {
                thread: thread.clone(),
                method: method.to_string(),
                params,
                reply,
            })
            .await
            .is_err()
        {
            let _ = write(
                &mut w,
                &trek_ipc::reply(&id, Err("Trek is shutting down.".into())),
            )
            .await;
            return;
        }
        let mut written = None;
        // The browser waits in Trek itself: dropped, its answer goes nowhere.
        let only_waits = method == "browser_wait";
        let first = tokio::select! {
            first = replies.recv() => first,
            _ = user_wrote(&steered, &thread), if only_waits => Ok(queued_or_cut(&replies)),
        };
        let answer = match first {
            Ok(Reply::Done(result)) => result,
            Ok(Reply::DoneForSure(result, w)) => {
                written = Some(w);
                result
            }
            Ok(Reply::WaitingOnPerson) => loop {
                tokio::select! {
                    done = replies.recv() => match done {
                        Ok(Reply::Done(result)) => break result,
                        Ok(Reply::DoneForSure(result, w)) => {
                            written = Some(w);
                            break result;
                        }
                        // Asked something more.
                        Ok(_) => {}
                        Err(_) => break Err("Trek stopped waiting for the person.".into()),
                    },
                    gone = r.fill_buf() => match gone {
                        Ok([]) | Err(_) => return,
                        Ok(buf) => {
                            let n = buf.len();
                            r.consume(n);
                        }
                    },
                }
            },
            Ok(waiting @ (Reply::Waiting(..) | Reply::WaitingOnThread(..))) => {
                let caller = thread;
                let (child, wait, thread) = match waiting {
                    Reply::Waiting(c, w) => (c, w, false),
                    Reply::WaitingOnThread(c, w) => (c, w, true),
                    Reply::Done(_) | Reply::DoneForSure(..) | Reply::WaitingOnPerson => {
                        unreachable!()
                    }
                };
                // Wait for the sub-agent, for as long as asked, and for as long as the caller
                // stays (a cancelled call drops its connection).
                let deadline = tokio::time::sleep(wait);
                tokio::pin!(deadline);
                let answer = loop {
                    tokio::select! {
                        done = replies.recv() => break match done {
                            Ok(Reply::Done(result)) => result,
                            _ if thread => Err("Trek stopped waiting for the thread.".into()),
                            _ => Err("Trek stopped waiting for the sub-agent.".into()),
                        },
                        _ = &mut deadline => break Ok(if thread {
                            json!({
                                "id": child,
                                "status": "working",
                                "note": format!("Still working after {} s. It carries on: call thread_status or read_thread again later.", wait.as_secs()),
                            })
                        } else {
                            json!({
                                "id": child,
                                "status": "running",
                                "note": format!("Still running after {} s. It carries on: Trek will send you its answer in a message when it finishes, or call task_status / task_result later.", wait.as_secs()),
                            })
                        }),
                        // What it waited for goes on, and is told of as if the wait had run out.
                        _ = user_wrote(&steered, &caller) => break Ok(if thread {
                            json!({
                                "id": child,
                                "status": "working",
                                "note": format!("{} The thread works on: read_thread with wait true goes on waiting for it.", trek_ipc::WAIT_CUT),
                            })
                        } else {
                            json!({
                                "id": child,
                                "status": "running",
                                "note": format!("{} The sub-agent works on: Trek will send you its answer in a message when it finishes, or pick it up with task_result and wait true.", trek_ipc::WAIT_CUT),
                            })
                        }),
                        gone = r.fill_buf() => match gone {
                            Ok([]) | Err(_) => return,
                            // Nothing should arrive mid-call; whatever does is dropped.
                            Ok(buf) => {
                                let n = buf.len();
                                r.consume(n);
                            }
                        },
                    }
                };
                // It may end just as the wait does. From here its answer finds nobody listening
                // and comes in a message, as promised; one that got in first is the answer.
                replies.close();
                match replies.try_recv() {
                    Ok(Reply::Done(result)) => result,
                    _ => answer,
                }
            }
            Err(_) => Err("Trek didn't answer.".into()),
        };
        // One that hung up is written to all the same (its end may be shut and not yet closed), so
        // that's looked at first.
        if written.is_some()
            && let Ok(Ok([]) | Err(_)) = tokio::time::timeout(Duration::ZERO, r.fill_buf()).await
        {
            return;
        }
        let Some(written) = written else {
            if write(&mut w, &trek_ipc::reply(&id, answer)).await.is_err() {
                return;
            }
            continue;
        };
        if !hand_over(&mut r, &mut w, &id, answer).await {
            return;
        }
        written.yes();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir() -> PathBuf {
        static N: AtomicUsize = AtomicUsize::new(0);
        let d = std::env::temp_dir().join(format!(
            "trek-ipc-app-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Answer every call with `answer`, from a thread standing in for the workspace.
    fn answer_with(
        calls: async_channel::Receiver<Call>,
        answer: impl Fn(&Call) -> Vec<Reply> + Send + 'static,
    ) -> std::thread::JoinHandle<Vec<(String, String, Value)>> {
        std::thread::spawn(move || {
            let mut seen = vec![];
            while let Ok(call) = calls.recv_blocking() {
                for r in answer(&call) {
                    let _ = call.reply.send_blocking(r);
                }
                seen.push((
                    call.thread.clone(),
                    call.method.clone(),
                    call.params.clone(),
                ));
            }
            seen
        })
    }

    #[test]
    fn only_trek_s_own_sessions_get_in() {
        let (server, calls) = IpcServer::start(&dir()).unwrap();
        let key = server.open_session(Some("thread-1"));
        let token = server
            .env(&key)
            .into_iter()
            .find(|(name, _)| name == trek_ipc::ENV_TOKEN)
            .unwrap()
            .1;
        assert_eq!(
            trek_core::session_secrets::scrub(&token, &trek_core::session_secrets::known())
                .to_string(),
            format!("[{} hidden]", trek_ipc::ENV_TOKEN)
        );
        // (A pipe's DACL is checked in trek-ipc's tests.)
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            assert_eq!(
                std::fs::metadata(&server.path)
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o777,
                0o600,
                "only the user can connect"
            );
        }
        let answers = answer_with(calls, |c| {
            vec![Reply::Done(Ok(json!({ "echo": c.params.clone() })))]
        });

        let good = server.client(&key);
        assert_eq!(
            good.call("task_status", &json!({"id": "x"})).unwrap(),
            json!({"echo": {"id": "x"}})
        );
        let wrong_token = trek_ipc::Client {
            token: "0".repeat(64),
            ..good.clone()
        };
        assert!(
            wrong_token
                .call("list_models", &json!({}))
                .unwrap_err()
                .contains("wrong token")
        );
        let unknown = trek_ipc::Client {
            session: "made-up".into(),
            ..good.clone()
        };
        assert!(
            unknown
                .call("list_models", &json!({}))
                .unwrap_err()
                .contains("doesn't know this agent session")
        );

        // A warmed-up session waits to be named; then it speaks for its thread.
        let warm = server.open_session(None);
        assert!(
            server
                .client(&warm)
                .call("list_models", &json!({}))
                .unwrap_err()
                .contains("isn't part of a thread yet")
        );
        // But for a server of the user's, which is the same in every thread: an agent lists
        // its tools as it starts.
        assert!(
            server
                .client(&warm)
                .call(trek_ipc::remote::TOOLS, &json!({"server": "linear"}))
                .is_ok()
        );
        server.bind(&warm, "thread-2");
        assert!(server.client(&warm).call("list_models", &json!({})).is_ok());
        server.close_session(&warm);
        assert!(
            server
                .client(&warm)
                .call("list_models", &json!({}))
                .is_err(),
            "an ended session is shut out"
        );

        let path = server.path.clone();
        drop(server);
        #[cfg(unix)]
        assert!(!path.exists(), "the socket goes with the server");
        // A pipe goes once the runtime has dropped the listener's task, a moment later. (Asking
        // whether it exists would open it.)
        #[cfg(windows)]
        {
            let started = std::time::Instant::now();
            while trek_ipc::Stream::connect(&path).is_ok() {
                assert!(
                    started.elapsed() < Duration::from_secs(5),
                    "the pipe goes with the server"
                );
                std::thread::sleep(Duration::from_millis(20));
            }
        }
        let seen = answers.join().unwrap();
        assert_eq!(
            seen.iter()
                .map(|(t, m, _)| (t.as_str(), m.as_str()))
                .collect::<Vec<_>>(),
            [
                ("thread-1", "task_status"),
                ("", "remote_tools"),
                ("thread-2", "list_models")
            ]
        );
    }

    /// The user writes to a thread whose agent waits for something through Trek: it hears so at
    /// once, and what it waited for is still going. Another thread's wait is nothing to do with it.
    #[test]
    fn a_wait_ends_as_the_user_writes() {
        let (server, calls) = IpcServer::start(&dir()).unwrap();
        // Held open, as by a workspace whose sub-agent is still at work.
        let (held_tx, held) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut open = vec![];
            while let Ok(call) = calls.recv_blocking() {
                let long = Duration::from_secs(600);
                let _ = match call.method.as_str() {
                    "read_thread" => {
                        (call.reply).send_blocking(Reply::WaitingOnThread("b".into(), long))
                    }
                    "browser_wait" => Ok(()),
                    _ => (call.reply).send_blocking(Reply::Waiting("c".into(), long)),
                };
                let _ = held_tx.send(call.method.clone());
                open.push(call);
            }
        });
        let key = server.open_session(Some("mine"));
        let other = server.open_session(Some("other"));
        let wait = |key: &str, method: &'static str| {
            let client = server.client(key);
            let wait = std::thread::spawn(move || client.call(method, &json!({"wait": true})));
            held.recv_timeout(Duration::from_secs(10)).unwrap();
            wait
        };
        let theirs = wait(&other, "task_result");
        for method in [
            "delegate_task",
            "task_result",
            "read_thread",
            "browser_wait",
        ] {
            let waiting = wait(&key, method);
            std::thread::sleep(Duration::from_millis(50));
            assert!(!waiting.is_finished(), "{method}");
            let began = std::time::Instant::now();
            server.user_wrote("mine", true);
            let said = waiting.join().unwrap().unwrap();
            assert!(began.elapsed() < Duration::from_secs(2), "{method}");
            let said = said.to_string();
            assert!(said.contains(trek_ipc::WAIT_CUT), "{method}: {said}");
            match method {
                "read_thread" => {
                    assert!(said.contains("\"working\"") && said.contains("wait true"))
                }
                "browser_wait" => {}
                _ => assert!(said.contains("\"running\"") && said.contains("task_result")),
            }
            // One begun before the message is read ends too; after, it's a wait as any other.
            let again = wait(&key, method).join().unwrap().unwrap().to_string();
            assert!(again.contains(trek_ipc::WAIT_CUT), "{method}: {again}");
            let mut asks = trek_ipc::UserWrote::new(Some(server.client(&key)));
            assert!(asks.wrote());
            server.user_wrote("mine", false);
            assert!(!asks.wrote() && !asks.sleep(Duration::from_millis(20)));
        }
        assert!(!theirs.is_finished(), "another thread's goes on");
        assert!(!trek_ipc::UserWrote::new(Some(server.client(&other))).wrote());
        assert!(!trek_ipc::UserWrote::default().wrote(), "nobody to ask");
    }

    #[test]
    fn a_cut_browser_wait_keeps_the_answer_that_was_on_its_way() {
        let said = |reply| match reply {
            Reply::Done(said) => said,
            _ => panic!("not an answer"),
        };
        let (tx, rx) = async_channel::unbounded();
        tx.try_send(Reply::Done(Err("Browser tools are off.".into())))
            .unwrap();
        assert_eq!(
            said(queued_or_cut(&rx)),
            Err("Browser tools are off.".into())
        );
        let (tx, rx) = async_channel::unbounded::<Reply>();
        let cut = said(queued_or_cut(&rx)).unwrap();
        assert_eq!(cut["text"], trek_ipc::WAIT_CUT);
        assert!(tx.is_closed(), "its worker is told");
    }

    /// An agent that never reads the message isn't kept from waiting for ever.
    #[test]
    fn a_message_ends_only_so_many_waits() {
        let (server, _calls) = IpcServer::start(&dir()).unwrap();
        let key = server.open_session(Some("mine"));
        let mut asks = trek_ipc::UserWrote::new(Some(server.client(&key)));
        server.user_wrote("mine", true);
        let cut = (0..CUTS + 5).filter(|_| asks.wrote()).count();
        assert_eq!(cut, CUTS as usize);
        server.user_wrote("mine", true);
        assert!(asks.wrote(), "a new message counts anew");
    }

    #[test]
    fn garbage_is_answered_and_oversized_frames_end_the_connection() {
        use std::io::{BufRead as _, BufReader, Write as _};
        let (server, calls) = IpcServer::start(&dir()).unwrap();
        let key = server.open_session(Some("t"));
        let _answers = answer_with(calls, |_| vec![Reply::Done(Ok(json!("fine")))]);
        let mut s = trek_ipc::Stream::connect(&server.path).unwrap();
        s.write_all(trek_ipc::encode(&trek_ipc::hello(&server.token, &key)).as_bytes())
            .unwrap();
        let mut r = BufReader::new(s.try_clone().unwrap());
        let mut line = String::new();
        r.read_line(&mut line).unwrap();
        assert_eq!(line.trim(), r#"{"ok":true}"#);
        s.write_all(b"not json\n").unwrap();
        line.clear();
        r.read_line(&mut line).unwrap();
        assert!(line.contains("not JSON"), "{line}");
        s.write_all(b"{\"id\":3}\n").unwrap();
        line.clear();
        r.read_line(&mut line).unwrap();
        assert!(
            line.contains("no method") && line.contains("\"id\":3"),
            "{line}"
        );
        // Over the limit: the connection closes rather than buffering it.
        let huge = vec![b'x'; trek_ipc::MAX_FRAME + 10];
        let _ = s.write_all(&huge);
        line.clear();
        let _ = r.read_line(&mut line);
        assert!(line.contains("Bad request"), "{line}");
        line.clear();
        assert_eq!(r.read_line(&mut line).unwrap_or(0), 0, "closed");
    }

    #[test]
    fn a_connection_that_says_nothing_is_closed_after_a_while() {
        use std::io::Read as _;
        let (server, _calls) = IpcServer::start(&dir()).unwrap();
        let mut s = trek_ipc::Stream::connect(&server.path).unwrap();
        let started = std::time::Instant::now();
        let mut buf = [0u8; 64];
        assert_eq!(s.read(&mut buf).unwrap_or(0), 0, "closed without a word");
        let waited = started.elapsed();
        assert!(
            waited >= HELLO_WITHIN - Duration::from_millis(100)
                && waited < HELLO_WITHIN + Duration::from_secs(5),
            "{waited:?}"
        );
    }

    #[test]
    fn a_waiting_call_returns_the_answer_or_running_when_time_is_up() {
        let (server, calls) = IpcServer::start(&dir()).unwrap();
        let key = server.open_session(Some("t"));
        let held: Arc<Mutex<Vec<async_channel::Sender<Reply>>>> = Default::default();
        let keep = held.clone();
        let _answers = answer_with(calls, move |c| match c.params["case"].as_str() {
            Some("quick") => vec![
                Reply::Waiting("child-1".into(), WAIT_DEFAULT),
                Reply::Done(Ok(json!({"id": "child-1", "status": "done"}))),
            ],
            _ => {
                // Never answered: the wait runs out.
                keep.lock().unwrap().push(c.reply.clone());
                vec![Reply::Waiting("child-2".into(), wait_for(&c.params))]
            }
        });
        let client = server.client(&key);
        assert_eq!(
            client
                .call("delegate_task", &json!({"case": "quick", "wait": true}))
                .unwrap()["status"],
            "done"
        );
        let started = std::time::Instant::now();
        let out = client
            .call(
                "delegate_task",
                &json!({"case": "slow", "wait": true, "timeout_seconds": 1}),
            )
            .unwrap();
        assert!(started.elapsed() >= Duration::from_secs(WAIT_MIN));
        assert_eq!(out["id"], "child-2");
        assert_eq!(out["status"], "running");
        // The connection gave up waiting: the workspace sees nobody listening any more, once
        // the closed side of the channel reaches it.
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        while !held.lock().unwrap()[0].is_closed() {
            assert!(
                std::time::Instant::now() < deadline,
                "the workspace still waits on the caller's behalf"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn a_call_waiting_on_a_thread_says_it_is_still_working_when_time_is_up() {
        let (server, calls) = IpcServer::start(&dir()).unwrap();
        let key = server.open_session(Some("t"));
        let held: Arc<Mutex<Vec<async_channel::Sender<Reply>>>> = Default::default();
        let keep = held.clone();
        let _answers = answer_with(calls, move |c| match c.params["case"].as_str() {
            Some("quick") => vec![
                Reply::WaitingOnThread("t-1".into(), WAIT_DEFAULT),
                Reply::Done(Ok(json!({"id": "t-1", "status": "finished"}))),
            ],
            _ => {
                keep.lock().unwrap().push(c.reply.clone());
                vec![Reply::WaitingOnThread("t-2".into(), wait_for(&c.params))]
            }
        });
        let client = server.client(&key);
        assert_eq!(
            client
                .call("read_thread", &json!({"case": "quick", "wait": true}))
                .unwrap()["status"],
            "finished"
        );
        let out = client
            .call(
                "read_thread",
                &json!({"case": "slow", "wait": true, "timeout_seconds": 1}),
            )
            .unwrap();
        assert_eq!(
            (out["id"].as_str(), out["status"].as_str()),
            (Some("t-2"), Some("working"))
        );
        assert!(
            out["note"].as_str().unwrap().contains("read_thread"),
            "{out}"
        );
    }

    #[test]
    fn a_call_given_up_stops_trek_waiting() {
        let (server, calls) = IpcServer::start(&dir()).unwrap();
        let key = server.open_session(Some("t"));
        let held: Arc<Mutex<Vec<async_channel::Sender<Reply>>>> = Default::default();
        let keep = held.clone();
        let _answers = answer_with(calls, move |c| {
            keep.lock().unwrap().push(c.reply.clone());
            vec![Reply::Waiting("child".into(), WAIT_DEFAULT)]
        });
        // As trek-mcp gives up a call its client cancelled: shut the connection from another thread.
        let mut conn = server.client(&key).connect().unwrap();
        let handle = conn.handle().unwrap();
        let call = std::thread::spawn(move || conn.call("delegate_task", &json!({"wait": true})));
        let started = std::time::Instant::now();
        let soon = |what: &str| {
            assert!(started.elapsed() < Duration::from_secs(30), "{what}");
            std::thread::sleep(Duration::from_millis(10));
        };
        while held.lock().unwrap().is_empty() {
            soon("the call reaches the workspace");
        }
        handle.shutdown().unwrap();
        assert!(call.join().unwrap().is_err());
        while !held.lock().unwrap()[0].is_closed() {
            soon("Trek stops waiting on the caller's behalf");
        }
    }

    /// An answer that has to arrive says whether it did: written to the caller, or not, as it left
    /// first.
    #[test]
    fn an_answer_says_whether_its_caller_got_it() {
        let (server, calls) = IpcServer::start(&dir()).unwrap();
        let key = server.open_session(Some("t"));
        let answer = |reply, with: Value| {
            let rt = tokio::runtime::Runtime::new().unwrap();
            rt.block_on(Reply::done_for_sure(&reply, Ok(with)))
        };
        let answered = |reply| answer(reply, json!("done"));
        for asks in [false, true] {
            let client = server.client(&key);
            let caller = std::thread::spawn(move || client.call("remote_call", &json!({})));
            let call = calls.recv_blocking().unwrap();
            if asks {
                call.reply.try_send(Reply::WaitingOnPerson).unwrap();
            }
            assert!(answered(call.reply));
            assert_eq!(caller.join().unwrap().unwrap(), json!("done"));
        }
        // Gone before the answer came, though Trek hasn't looked at that yet.
        let mut conn = server.client(&key).connect().unwrap();
        let hang_up = conn.handle().unwrap();
        let caller = std::thread::spawn(move || conn.call("remote_call", &json!({})));
        let call = calls.recv_blocking().unwrap();
        hang_up.shutdown().unwrap();
        assert!(caller.join().unwrap().is_err());
        std::thread::sleep(Duration::from_millis(200));
        assert!(!answered(call.reply), "nobody was there to read it");
        // There, and never reading: not an answer it has, whether the system took all of it (a
        // short one, and on Windows any) or not.
        use std::io::Write as _;
        let there = || {
            let mut s = trek_ipc::Stream::connect(&server.path).unwrap();
            let hello = trek_ipc::encode(&trek_ipc::hello(&server.token, &key));
            s.write_all((hello + "{\"id\":1,\"method\":\"remote_call\"}\n").as_bytes())
                .unwrap();
            (s, calls.recv_blocking().unwrap())
        };
        for long in [json!("done"), json!("x".repeat(trek_ipc::MAX_FRAME - 100))] {
            let (caller, call) = there();
            assert!(!answer(call.reply, long), "nobody read it");
            drop(caller);
        }
        // It read the answer, which asked to be acknowledged, and said nothing.
        let (caller, call) = there();
        let mut reads = std::io::BufReader::new(caller.try_clone().unwrap());
        let read = std::thread::spawn(move || {
            let mut frame = || trek_ipc::read_frame(&mut reads, trek_ipc::MAX_FRAME);
            (frame().unwrap(), frame().unwrap())
        });
        assert!(!answered(call.reply));
        let (_hello, got) = read.join().unwrap();
        let got: Value = serde_json::from_str(&got.unwrap()).unwrap();
        assert_eq!(
            (&got["result"], &got["ack"]),
            (&json!("done"), &json!(true))
        );
        drop(caller);
        // Taken, and dropped before it was written.
        let (reply, rx) = async_channel::unbounded();
        let taken = std::thread::spawn(move || drop(rx.recv_blocking().unwrap()));
        assert!(!answered(reply));
        taken.join().unwrap();
    }

    /// An answer that has to arrive waits for a caller that is slow to read it and to say so, and
    /// not past the deadline for one that never does. Another call's word isn't this one's.
    #[test]
    fn an_answer_waits_for_its_caller_to_say_it_has_it() {
        use tokio::io::BufReader;
        let rt = tokio::runtime::Runtime::new().unwrap();
        let answer = || Ok(json!("x".repeat(4096)));
        // It holds 64 bytes, as a socket or a pipe holds only so much unread.
        let ends = || {
            let (trek, caller) = tokio::io::duplex(64);
            let (r, w) = tokio::io::split(trek);
            (BufReader::new(r), w, BufReader::new(caller))
        };
        rt.block_on(async {
            for (says, taken) in [(1, true), (2, false)] {
                let (mut r, mut w, mut caller) = ends();
                let reads = tokio::spawn(async move {
                    tokio::time::sleep(Duration::from_millis(300)).await;
                    let mut line = String::new();
                    caller.read_line(&mut line).await.unwrap();
                    let ack = trek_ipc::encode(&trek_ipc::ack(&json!(says)));
                    caller.get_mut().write_all(ack.as_bytes()).await.unwrap();
                    (line.len(), caller)
                });
                let got = hand_over(&mut r, &mut w, &json!(1), answer()).await;
                assert_eq!(got, taken, "it said it has the answer to {says}");
                assert!(reads.await.unwrap().0 > 4096);
            }

            let (mut r, mut w, _there_and_not_reading) = ends();
            let started = std::time::Instant::now();
            assert!(!hand_over(&mut r, &mut w, &json!(1), answer()).await);
            assert!(started.elapsed() >= TAKEN_WITHIN, "not before the deadline");
        });
    }

    #[test]
    fn waits_are_bounded() {
        assert_eq!(wait_for(&json!({})), WAIT_DEFAULT);
        assert_eq!(
            wait_for(&json!({"timeout_seconds": 1})),
            Duration::from_secs(WAIT_MIN)
        );
        assert_eq!(
            wait_for(&json!({"timeout_seconds": 99999})),
            Duration::from_secs(WAIT_MAX)
        );
    }
}
