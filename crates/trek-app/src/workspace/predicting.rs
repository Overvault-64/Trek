//! Which model writes the composer's predicted next message (`trek_predict`), whether one can
//! run on this computer, and what a thread gives it to go on.
//!
//! In order: Apple's on-device model where it runs (a Mac with Apple Intelligence on), else a
//! model the user serves on this computer themselves (Ollama, LM Studio). Nothing else: a
//! thread's text is never sent to a hosted service for a prediction, so where neither is there
//! the feature is off and Settings says why.

use super::Workspace;
#[cfg(target_os = "macos")]
use gpui_kit::AppContext as _;
use gpui_kit::Context;
use std::sync::{Arc, Mutex};
use trek_core::AgentId;
use trek_core::detect::Availability;
use trek_core::store::Item;
use trek_predict::{Predict, Turn};

/// Where predictions are written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// Apple's on-device model.
    OnDevice,
    /// A model of a server on this computer.
    Local {
        /// The provider's id (`ollama`) and name ("Ollama").
        server: String,
        name: String,
        model: String,
        /// The server's address is this computer's own, so what it's sent stays here.
        here: bool,
    },
}

impl Source {
    /// How Settings keeps a local server's model (`ollama/qwen2.5:3b`).
    pub fn key(&self) -> Option<String> {
        match self {
            Source::OnDevice => None,
            Source::Local { server, model, .. } => Some(format!("{server}/{model}")),
        }
    }
}

/// What the workspace knows of the models that can write predictions.
#[derive(Default)]
pub struct Predicting {
    /// A model in place of a real one: tests, and the isolated app when asked (`control predict`).
    pub stand_in: Option<Arc<dyn Predict>>,
    /// Apple's model on this Mac: its helper and what that said, once asked.
    #[cfg(target_os = "macos")]
    on_device: Option<(std::path::PathBuf, trek_predict::apple::State)>,
    /// The helper is being found (or built) and asked.
    looking: bool,
    /// The model made for the source in use, kept so the helper it started stays up.
    made: Mutex<Option<(Source, Arc<dyn Predict>)>>,
}

/// How many of a thread's newest items are read for its last few messages.
const ITEMS_READ: usize = 80;

/// Whether `url` is this computer's own address.
fn is_here(url: &str) -> bool {
    let host = url.split("://").nth(1).unwrap_or(url);
    let host = host.split('/').next().unwrap_or_default();
    let name = match host.rsplit_once(':') {
        Some((name, port)) if port.chars().all(|c| c.is_ascii_digit()) => name,
        _ => host,
    };
    matches!(name, "127.0.0.1" | "localhost" | "[::1]" | "::1")
}

/// A model a local server lists that can write a sentence here: not one that runs elsewhere
/// (Ollama's hosted models), and not one that only embeds text.
fn writes_here(model: &str) -> bool {
    !trek_predict::local::runs_elsewhere(model) && !model.to_ascii_lowercase().contains("embed")
}

impl Workspace {
    /// Whether Apple's on-device model (or what stands in for it) can write predictions now.
    fn on_device_ready(&self) -> bool {
        if self.predicting.stand_in.is_some() {
            return true;
        }
        #[cfg(target_os = "macos")]
        {
            matches!(
                self.predicting.on_device,
                Some((_, trek_predict::apple::State::Ready))
            )
        }
        #[cfg(not(target_os = "macos"))]
        {
            false
        }
    }

    /// The local servers' models that could write predictions, the first server's first.
    pub fn prediction_models(&self) -> Vec<Source> {
        self.agents
            .iter()
            .filter(|a| a.availability == Availability::Ready)
            .filter(|a| !self.settings.disabled_agents.contains(&a.agent.key()))
            .filter_map(|a| {
                let AgentId::Direct(id) = &a.agent else {
                    return None;
                };
                let provider = trek_core::catalog::direct_provider(id).filter(|p| p.local)?;
                let here = is_here(&provider.url());
                Some(
                    a.models
                        .iter()
                        .filter(|m| writes_here(m))
                        .map(move |m| Source::Local {
                            server: id.clone(),
                            name: provider.name.to_string(),
                            model: m.clone(),
                            here,
                        }),
                )
            })
            .flatten()
            .collect()
    }

    /// Where predictions would be written now: on-device first, else the local model the user
    /// chose (or the first there is). `None`: nowhere.
    pub fn prediction_source(&self) -> Option<Source> {
        if self.on_device_ready() {
            return Some(Source::OnDevice);
        }
        let models = self.prediction_models();
        let chosen = self.settings.general.predict_model.as_deref();
        models
            .iter()
            .find(|m| m.key().as_deref() == chosen)
            .or(models.first())
            .cloned()
    }

    /// With nowhere to write them: why, for Settings.
    pub fn predictions_off_because(&self) -> Option<String> {
        if self.prediction_source().is_some() {
            return None;
        }
        let here = crate::words::words().this_computer;
        let server = format!(
            "A model server on {here} works too: start Ollama, LM Studio or llama.cpp and Trek uses a model it serves."
        );
        #[cfg(target_os = "macos")]
        {
            let why = match &self.predicting.on_device {
                Some((_, state)) => state.why().unwrap_or_default(),
                None if self.predicting.looking => "Looking for Apple's on-device model.",
                None => trek_predict::apple::State::Missing
                    .why()
                    .unwrap_or_default(),
            };
            Some(format!("{why} {server}"))
        }
        #[cfg(not(target_os = "macos"))]
        {
            Some(format!(
                "Predictions are written by a model on {here}, and none is running. {server}"
            ))
        }
    }

    /// Whether the composer predicts: there's somewhere to write predictions, and the switch is
    /// on. Until the user sets it, it's on only where Apple's on-device model writes them.
    /// Asked on every key, so the common answers come without listing the servers' models.
    pub fn predictions_on(&self) -> bool {
        match self.settings.general.predict_next {
            Some(false) => false,
            None => self.on_device_ready(),
            Some(true) => self.prediction_source().is_some(),
        }
    }

    /// The model to ask, when the composer predicts.
    pub fn predictor(&self) -> Option<Arc<dyn Predict>> {
        if !self.predictions_on() {
            return None;
        }
        if let Some(stand_in) = &self.predicting.stand_in {
            return Some(stand_in.clone());
        }
        let source = self.prediction_source()?;
        let mut made = self
            .predicting
            .made
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some((made_for, model)) = made.as_ref()
            && *made_for == source
        {
            return Some(model.clone());
        }
        let model: Arc<dyn Predict> = match &source {
            #[cfg(target_os = "macos")]
            Source::OnDevice => {
                let (helper, _) = self.predicting.on_device.as_ref()?;
                Arc::new(trek_predict::apple::Apple::new(helper.clone()))
            }
            #[cfg(not(target_os = "macos"))]
            Source::OnDevice => return None,
            Source::Local { server, model, .. } => {
                let provider = trek_core::catalog::direct_provider(server)?;
                Arc::new(trek_predict::local::Local::new(
                    provider.url(),
                    model.clone(),
                ))
            }
        };
        *made = Some((source, model.clone()));
        Some(model)
    }

    /// Drop the model in use (and with it Apple's helper, if it ran): the next prediction makes
    /// one again.
    pub fn forget_predictor(&self) {
        *self
            .predicting
            .made
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = None;
    }

    /// Forget what was learned of Apple's on-device model, as before it was looked for.
    pub fn forget_on_device_model(&mut self) {
        #[cfg(target_os = "macos")]
        {
            self.predicting.on_device = None;
        }
        self.forget_predictor();
    }

    /// Find Apple's on-device model's helper (bundled, or built once into the data folder) and
    /// ask it whether the model can run on this Mac. Off the window's thread; `force` asks even
    /// where real agents aren't looked for (the isolated app, on request).
    pub fn look_for_on_device_model(&mut self, force: bool, cx: &mut Context<Self>) {
        #[cfg(target_os = "macos")]
        {
            if self.predicting.looking || !(force || trek_core::paths::real_agents()) {
                return;
            }
            self.predicting.looking = true;
            let found = cx.background_spawn(async move {
                let exe = std::env::current_exe().ok();
                let exe_dir = exe.as_deref().and_then(std::path::Path::parent);
                let bin = trek_core::paths::data_dir().join("bin");
                trek_predict::apple::ensure(exe_dir, &bin).map(|helper| {
                    let state = trek_predict::apple::probe(&helper);
                    (helper, state)
                })
            });
            let task = cx.spawn(async move |this, cx| {
                let found = found.await;
                let _ = this.update(cx, |this, cx| {
                    this.predicting.looking = false;
                    this.predicting.on_device = Some(found.unwrap_or_else(|e| {
                        tracing::warn!("prediction helper unavailable: {e}");
                        (Default::default(), trek_predict::apple::State::Missing)
                    }));
                    this.forget_predictor();
                    cx.notify();
                });
            });
            self.keep(task);
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (force, cx);
        }
    }

    /// A thread's last few messages for a prediction: what the user wrote and what the agent
    /// answered, an answer's parts (its words between tool calls) as one message. Tool output and
    /// reasoning aren't read.
    pub fn prediction_turns(&self, thread: &str) -> Vec<Turn> {
        let Some(live) = self.live.get(thread) else {
            return Vec::new();
        };
        let from = live.items.len().saturating_sub(ITEMS_READ);
        let mut turns: Vec<Turn> = Vec::new();
        for item in &live.items[from..] {
            let (user, text) = match item {
                // Not a command Trek answered itself (`/model`): that's no part of the talk.
                Item::User { text, aside, .. } if !(*aside && text.starts_with('/')) => {
                    (true, text)
                }
                Item::Assistant { text } => (false, text),
                _ => continue,
            };
            if text.trim().is_empty() {
                continue;
            }
            match turns.last_mut() {
                Some(last) if !user && !last.user => {
                    last.text.push_str("\n\n");
                    last.text.push_str(text);
                }
                _ => turns.push(Turn {
                    user,
                    text: text.clone(),
                }),
            }
        }
        turns
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_this_computer_s_own_addresses_are_here() {
        for url in [
            "http://127.0.0.1:11434/v1",
            "http://localhost:1234/v1",
            "http://[::1]:11434/v1",
            "127.0.0.1:11434",
        ] {
            assert!(is_here(url), "{url}");
        }
        for url in [
            "http://192.168.1.20:11434/v1",
            "https://ollama.example.com/v1",
            "http://localhost.example.com:1234/v1",
        ] {
            assert!(!is_here(url), "{url}");
        }
    }

    #[test]
    fn hosted_and_embedding_models_write_no_predictions() {
        assert!(writes_here("qwen2.5:3b"));
        assert!(!writes_here("gpt-oss:120b-cloud"));
        assert!(!writes_here("nomic-embed-text:latest"));
    }
}
