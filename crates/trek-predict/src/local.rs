//! A model server on this computer (Ollama, LM Studio): where Apple's on-device model can't run,
//! a prediction is asked of a model the user already serves themselves, over the server's
//! OpenAI-style `chat/completions`. Only a server Trek lists as local is ever given here.

use crate::{Asked, Failure, Predict, Predicted};
use std::time::Duration;

/// How long one answer may take: a local model may have to load first.
const ANSWER_WAIT: Duration = Duration::from_secs(30);

/// One model of a local server.
pub struct Local {
    /// The server's OpenAI-style root (`http://127.0.0.1:11434/v1`).
    base: String,
    model: String,
    client: reqwest::Client,
}

impl Local {
    pub fn new(base: impl Into<String>, model: impl Into<String>) -> Self {
        Self {
            base: base.into().trim_end_matches('/').to_string(),
            model: model.into(),
            // Never through a proxy, and never on to wherever an answer points: the text is for
            // this server and nobody else, and a 307 or 308 would post it again to another.
            client: reqwest::Client::builder()
                .timeout(ANSWER_WAIT)
                .no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .unwrap_or_default(),
        }
    }
}

/// Whether a model a local server lists runs somewhere else: Ollama serves hosted models beside
/// the ones on disk, named `…-cloud` or tagged `:cloud`. A prediction is never asked of those.
pub fn runs_elsewhere(model: &str) -> bool {
    let name = model.to_ascii_lowercase();
    name.ends_with("-cloud") || name.ends_with(":cloud")
}

/// What's posted for `asked`.
fn body(model: &str, asked: &Asked) -> serde_json::Value {
    serde_json::json!({
        "model": model,
        "messages": [
            { "role": "system", "content": asked.instructions },
            { "role": "user", "content": asked.prompt },
        ],
        "max_tokens": asked.max_tokens,
        // Its likeliest answer, as Apple's model gives (`helper/main.swift`).
        "temperature": 0,
        "stream": false,
    })
}

impl Predict for Local {
    fn predict(&self, asked: Asked) -> Predicted {
        let request = self
            .client
            .post(format!("{}/chat/completions", self.base))
            .json(&body(&self.model, &asked));
        // Dropping this future drops the request, and the connection with it: the server stops.
        Box::pin(async move {
            let response = request
                .send()
                .await
                .map_err(|e| Failure::Unavailable(format!("the model server: {e}")))?;
            if !response.status().is_success() {
                return Err(Failure::Other(format!(
                    "the model server answered {}",
                    response.status()
                )));
            }
            let v: serde_json::Value = response
                .json()
                .await
                .map_err(|e| Failure::Other(format!("the model server: {e}")))?;
            v["choices"][0]["message"]["content"]
                .as_str()
                .map(String::from)
                .ok_or(Failure::Other("the model server sent no text".into()))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// A server on the loopback that answers one request with `reply`, and hands back what it
    /// was sent.
    async fn serve_once(
        status: &'static str,
        reply: &'static str,
    ) -> (String, tokio::task::JoinHandle<String>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/v1", listener.local_addr().unwrap());
        let served = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut got = Vec::new();
            let mut buf = [0u8; 4096];
            // Headers, then as much body as they announce.
            loop {
                let n = socket.read(&mut buf).await.unwrap();
                got.extend_from_slice(&buf[..n]);
                let text = String::from_utf8_lossy(&got).to_string();
                if let Some((head, body)) = text.split_once("\r\n\r\n") {
                    let length = head
                        .lines()
                        .find_map(|l| {
                            l.to_ascii_lowercase()
                                .strip_prefix("content-length:")
                                .map(|v| v.trim().parse::<usize>().unwrap())
                        })
                        .unwrap_or(0);
                    if body.len() >= length || n == 0 {
                        break;
                    }
                }
                if n == 0 {
                    break;
                }
            }
            let response = format!(
                "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{reply}",
                reply.len()
            );
            socket.write_all(response.as_bytes()).await.unwrap();
            let _ = socket.shutdown().await;
            String::from_utf8_lossy(&got).to_string()
        });
        (base, served)
    }

    fn asked() -> Asked {
        Asked {
            instructions: "Finish the sentence.".into(),
            prompt: "Unfinished message: write a function that\nFinished message:".into(),
            max_tokens: 40,
        }
    }

    #[tokio::test]
    async fn a_local_server_is_asked_once_for_a_short_answer() {
        let (base, served) = serve_once(
            "200 OK",
            r#"{"choices":[{"message":{"role":"assistant","content":"write a function that sorts."}}]}"#,
        )
        .await;
        let answer = Local::new(format!("{base}/"), "qwen2.5:3b")
            .predict(asked())
            .await;
        assert_eq!(answer, Ok("write a function that sorts.".into()));
        let got = served.await.unwrap();
        assert!(got.starts_with("POST /v1/chat/completions "), "{got}");
        let sent: serde_json::Value =
            serde_json::from_str(got.split_once("\r\n\r\n").unwrap().1).unwrap();
        assert_eq!(sent["model"], "qwen2.5:3b");
        assert_eq!(sent["stream"], false);
        assert_eq!(sent["max_tokens"], 40);
        assert_eq!(sent["messages"][0]["role"], "system");
        assert_eq!(sent["messages"][1]["content"], asked().prompt);
        // No key goes to a server on this computer.
        assert!(!got.to_ascii_lowercase().contains("authorization"), "{got}");
    }

    #[tokio::test]
    async fn a_server_that_fails_or_is_gone_is_a_failure_not_a_text() {
        let (base, served) = serve_once("500 Internal Server Error", r#"{"error":"no"}"#).await;
        let answer = Local::new(base, "m").predict(asked()).await;
        assert!(matches!(answer, Err(Failure::Other(_))), "{answer:?}");
        served.await.unwrap();
        let (base, served) = serve_once("200 OK", r#"{"choices":[]}"#).await;
        let answer = Local::new(base, "m").predict(asked()).await;
        assert!(matches!(answer, Err(Failure::Other(_))), "{answer:?}");
        served.await.unwrap();
        // Nothing listens there.
        let answer = Local::new("http://127.0.0.1:9/v1", "m")
            .predict(asked())
            .await;
        assert!(matches!(answer, Err(Failure::Unavailable(_))), "{answer:?}");
    }

    /// A server that answers "ask over there" is not followed: the thread's text was for it
    /// alone, and a 307 or 308 would have it posted again to the other address.
    #[tokio::test]
    async fn a_redirect_is_not_followed_with_the_text() {
        for status in ["307 Temporary Redirect", "308 Permanent Redirect"] {
            let other = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let there = format!("http://{}/v1/chat/completions", other.local_addr().unwrap());
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let base = format!("http://{}/v1", listener.local_addr().unwrap());
            let served = tokio::spawn(async move {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut buf = [0u8; 4096];
                let _ = socket.read(&mut buf).await.unwrap();
                let response = format!(
                    "HTTP/1.1 {status}\r\nlocation: {there}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
                );
                socket.write_all(response.as_bytes()).await.unwrap();
                let _ = socket.shutdown().await;
            });
            let answer = Local::new(base, "m").predict(asked()).await;
            served.await.unwrap();
            assert!(
                matches!(answer, Err(Failure::Other(_))),
                "{status}: {answer:?}"
            );
            // Nobody came to the other address.
            let came = tokio::time::timeout(Duration::from_millis(300), other.accept()).await;
            assert!(came.is_err(), "{status}: the text was sent on");
        }
    }

    #[test]
    fn a_hosted_model_on_a_local_server_is_never_asked() {
        assert!(runs_elsewhere("gpt-oss:120b-cloud"));
        assert!(runs_elsewhere("qwen3-coder:480b-cloud"));
        assert!(runs_elsewhere("glm-4.6:cloud"));
        assert!(runs_elsewhere("Kimi-K2:Cloud"));
        assert!(!runs_elsewhere("qwen2.5:3b"));
        assert!(!runs_elsewhere("llama3.2"));
        assert!(!runs_elsewhere("cloudy-model:7b"));
    }
}
