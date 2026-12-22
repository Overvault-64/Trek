//! The composer's prediction: grey text after the caret with the next few letters or words the
//! user is about to write, shown only where it's likely right. The conversation's own words come
//! first ([`from_conversation`]): the end of a word only one of its words starts with, or what
//! followed the last few words typed where it has them. Else, in a word, a small model finishes
//! that word. Nothing is offered for an empty prompt or after a space: replayed over real
//! messages, a small model's guess at a next message or at the words after one was hardly ever
//! right in full.
//!
//! What a model is asked is in [`ask`], and what's kept of its answer in [`suggestion`]; both are
//! the same whichever model answers. The models: Apple's on-device one through a Swift helper
//! ([`apple`]), or a model server on this computer ([`local`]). Nothing here knows a hosted
//! service: a thread's text is never sent to one for a prediction.

pub mod apple;
pub mod local;
mod nearby;
mod prompt;
mod tidy;

pub use nearby::from_conversation;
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

/// A request given up before its answer came: something newer took its place at the model. It is
/// no answer, so nothing is to be remembered of it, and the same thing may be asked again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cancelled;

/// The text to draw after the caret for `request`: from the conversation's own words, else from
/// `model`. `Ok(None)`: nothing worth showing (nothing to go on, the model failed, or its answer
/// didn't fit what's typed). `Err(Cancelled)`: the model never answered this request, which says
/// nothing about it.
pub async fn suggest(model: &dyn Predict, request: &Request) -> Result<Option<String>, Cancelled> {
    if let Some(said) = from_conversation(request) {
        return Ok(Some(said));
    }
    let Some(asked) = ask(request) else {
        return Ok(None);
    };
    match model.predict(asked).await {
        Ok(raw) => Ok(suggestion(request, &raw)),
        Err(Failure::Cancelled) => Err(Cancelled),
        Err(e) => {
            tracing::debug!("prediction: {e}");
            Ok(None)
        }
    }
}

/// A stand-in for a model, for tests and the isolated app: it answers from a script and keeps
/// what it was asked.
#[derive(Default)]
pub struct Scripted {
    answer: Mutex<Option<Answer>>,
    asked: Mutex<Vec<Asked>>,
}

type Answer = Box<dyn Fn(&Asked) -> Result<String, Failure> + Send>;

impl Scripted {
    /// Answers every request with what `answer` returns for it (`None`: fails).
    pub fn new(answer: impl Fn(&Asked) -> Option<String> + Send + 'static) -> Self {
        Self::answering(move |asked| answer(asked).ok_or(Failure::Other("no answer".into())))
    }

    /// Answers every request with what `answer` returns for it, a failure of its choosing
    /// included (a request cancelled by a newer one, say).
    pub fn answering(answer: impl Fn(&Asked) -> Result<String, Failure> + Send + 'static) -> Self {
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
        let answer = match self.answer.lock().unwrap().as_ref() {
            Some(answer) => answer(&asked),
            None => Err(Failure::Other("no answer".into())),
        };
        self.asked.lock().unwrap().push(asked);
        Box::pin(async move { answer })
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
                    .contains("Unfinished message: can you also add a fallb")
            );
            Some("\"can you also add a fallback for the empty case?\"\n\nSure!".into())
        });
        let request = Request {
            turns: vec![],
            typed: "can you also add a fallb".into(),
        };
        assert_eq!(suggest(&model, &request).await, Ok(Some("ack".into())));
        assert_eq!(model.asked().len(), 1);
    }

    /// What the conversation settles is offered without asking a model; what it doesn't, after
    /// a space, isn't guessed at.
    #[tokio::test]
    async fn the_conversation_comes_first_and_nothing_is_guessed_after_a_space() {
        let model = Scripted::new(|_| Some("unused".into()));
        let request = |typed: &str| Request {
            turns: vec![
                Turn {
                    user: true,
                    text: "why is the badge missing".into(),
                },
                Turn {
                    user: false,
                    text: "The draft indicator only renders while the composer is focused.".into(),
                },
            ],
            typed: typed.into(),
        };
        assert_eq!(
            suggest(&model, &request("so the draft indi")).await,
            Ok(Some("cator".into()))
        );
        assert_eq!(
            suggest(&model, &request("ok but the draft indicator ")).await,
            Ok(Some("only renders while".into()))
        );
        assert_eq!(suggest(&model, &request("and what about ")).await, Ok(None));
        assert_eq!(suggest(&model, &request("")).await, Ok(None));
        assert!(model.asked().is_empty());
    }

    #[tokio::test]
    async fn nothing_to_go_on_asks_no_model() {
        let model = Scripted::new(|_| Some("hello".into()));
        let empty = Request::default();
        assert_eq!(suggest(&model, &empty).await, Ok(None));
        assert!(model.asked().is_empty());
    }

    #[tokio::test]
    async fn a_model_that_fails_shows_nothing() {
        let model = Scripted::new(|_| None);
        let request = Request {
            turns: vec![],
            typed: "write a function tha".into(),
        };
        assert_eq!(suggest(&model, &request).await, Ok(None));
    }

    /// A request a newer one cancelled was never answered: that is told apart from a model with
    /// nothing to say, so whoever asked doesn't keep "nothing" for it.
    #[tokio::test]
    async fn a_cancelled_request_is_not_an_answer() {
        let model = Scripted::answering(|_| Err(Failure::Cancelled));
        let request = Request {
            turns: vec![],
            typed: "write a function tha".into(),
        };
        assert_eq!(suggest(&model, &request).await, Err(Cancelled));
        let refused = Scripted::answering(|_| Err(Failure::Refused));
        assert_eq!(suggest(&refused, &request).await, Ok(None));
    }
}
