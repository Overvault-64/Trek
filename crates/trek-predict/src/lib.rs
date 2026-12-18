//! The composer's predicted next message: grey text after the caret that guesses what the user
//! is about to write. With nothing typed it's a whole next message, from the conversation; while
//! typing it's the rest of the sentence.
//!
//! What a model is asked is in [`ask`], and what's kept of its answer in [`suggestion`]; both are
//! the same whichever model answers. The models: Apple's on-device one through a Swift helper
//! ([`apple`]), or a model server on this computer ([`local`]). Nothing here knows a hosted
//! service: a thread's text is never sent to one for a prediction.

pub mod apple;
pub mod local;
mod prompt;
mod tidy;

pub use prompt::{Asked, Request, Turn, ask, redact};
pub use tidy::suggestion;

use std::future::Future;
use std::pin::Pin;
use std::sync::Mutex;

/// Why a model gave no text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// Asked to stop: something newer was asked, or nobody waits any more.
    Cancelled,
    /// The model declined (its own guardrails).
    Refused,
    /// It can't run here now; the reason, for the log.
    Unavailable(String),
    Other(String),
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Failure::Cancelled => f.write_str("cancelled"),
            Failure::Refused => f.write_str("the model declined"),
            Failure::Unavailable(why) | Failure::Other(why) => f.write_str(why),
        }
    }
}

/// A model's answer on its way. Dropping it gives the request up: the model is told to stop.
pub type Predicted = Pin<Box<dyn Future<Output = Result<String, Failure>> + Send>>;

/// A model that can be asked for a short text. `predict` is awaited on Trek's tokio runtime
/// (`trek_core::runtime`).
pub trait Predict: Send + Sync {
    fn predict(&self, asked: Asked) -> Predicted;
}

/// The text to draw after the caret for `request`, from `model`. `None`: nothing worth showing
/// (nothing to go on, the model failed, or its answer didn't fit what's typed).
pub async fn suggest(model: &dyn Predict, request: &Request) -> Option<String> {
    let asked = ask(request)?;
    match model.predict(asked).await {
        Ok(raw) => suggestion(request, &raw),
        Err(Failure::Cancelled) => None,
        Err(e) => {
            tracing::debug!("prediction: {e}");
            None
        }
    }
}

/// A stand-in for a model, for tests and the isolated app: it answers from a script and keeps
/// what it was asked.
#[derive(Default)]
pub struct Scripted {
    answer: Mutex<Option<Box<dyn Fn(&Asked) -> Option<String> + Send>>>,
    asked: Mutex<Vec<Asked>>,
}

impl Scripted {
    /// Answers every request with what `answer` returns for it (`None`: fails).
    pub fn new(answer: impl Fn(&Asked) -> Option<String> + Send + 'static) -> Self {
        Self {
            answer: Mutex::new(Some(Box::new(answer))),
            asked: Mutex::default(),
        }
    }

    /// Everything asked so far, oldest first.
    pub fn asked(&self) -> Vec<Asked> {
        self.asked.lock().unwrap().clone()
    }
}

impl Predict for Scripted {
    fn predict(&self, asked: Asked) -> Predicted {
        let answer = self.answer.lock().unwrap().as_ref().and_then(|f| f(&asked));
        self.asked.lock().unwrap().push(asked);
        Box::pin(async move { answer.ok_or(Failure::Other("no answer".into())) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_suggestion_is_the_model_s_answer_tidied_for_what_is_typed() {
        let model = Scripted::new(|asked| {
            // What's typed is in the prompt, word for word.
            assert!(
                asked
                    .prompt
                    .contains("Unfinished message: can you also add")
            );
            Some("\"can you also add a test for the empty case?\"\n\nSure!".into())
        });
        let request = Request {
            turns: vec![],
            typed: "can you also add".into(),
        };
        assert_eq!(
            suggest(&model, &request).await.as_deref(),
            Some(" a test for the empty case?")
        );
        assert_eq!(model.asked().len(), 1);
    }

    #[tokio::test]
    async fn nothing_to_go_on_asks_no_model() {
        let model = Scripted::new(|_| Some("hello".into()));
        let empty = Request::default();
        assert_eq!(suggest(&model, &empty).await, None);
        assert!(model.asked().is_empty());
    }

    #[tokio::test]
    async fn a_model_that_fails_shows_nothing() {
        let model = Scripted::new(|_| None);
        let request = Request {
            turns: vec![],
            typed: "write a function that".into(),
        };
        assert_eq!(suggest(&model, &request).await, None);
    }
}
