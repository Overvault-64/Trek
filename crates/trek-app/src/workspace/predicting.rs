//! Which model writes the composer's predicted next message (`trek_predict`), whether one can
//! run on this computer, and what a thread gives it to go on.
//!
//! In order: Apple's on-device model where it runs (a Mac with Apple Intelligence on), else a
//! model the user serves themselves (Ollama, LM Studio), once they turned the switch on for that
//! very model. Nothing else: a thread's text is never sent to a hosted service for a prediction,
//! so where neither is there the feature is off and Settings says why.
//!
//! A yes covers what Settings' row named when it was given, and no more (`Workspace::allowed`):
//! one for Apple's model is none for a server, one for a server's model is none for another
//! server or model, and a server at an address that isn't this computer's own needs one given
//! while the row named that address. So nothing here falls back from one source to the next.

use super::Workspace;
#[cfg(target_os = "macos")]
use gpui_kit::AppContext as _;
use gpui_kit::Context;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use trek_core::AgentId;
use trek_core::detect::Availability;
use trek_core::store::Item;
use trek_i18n::t;
use trek_predict::{Predict, Turn};

/// Where predictions are written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// Apple's on-device model.
    OnDevice,
    /// A model of a server the user runs themselves.
    Local {
        /// The provider's id (`ollama`) and name ("Ollama").
        server: String,
        name: String,
        model: String,
        /// Where the server answers (`http://127.0.0.1:11434/v1`).
        url: String,
        /// That address is this computer's own, so what it's sent stays here.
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

    /// Where a thread's text goes when that isn't this computer: the server's address as
    /// Settings names it and keeps the user's yes to it (`192.168.1.20:11434`).
    pub fn elsewhere(&self) -> Option<String> {
        match self {
            Source::Local {
                url, here: false, ..
            } => Some(address(url).to_string()),
            _ => None,
        }
    }
}

/// What the workspace knows of the models that can write predictions.
#[derive(Default)]
pub struct Predicting {
    /// A model in place of the device's own: tests, and the isolated app when asked (`control
    /// predict`).
    pub stand_in: Option<Arc<dyn Predict>>,
    /// A model in place of any server's, so a test sees what a server would be asked without
    /// one being called.
    pub server_stand_in: Option<Arc<dyn Predict>>,
    /// A server's address in place of its own (`ollama` to its URL): tests, and the isolated app
    /// when asked, to stage a server that isn't on this computer.
    pub served_at: HashMap<String, String>,
    /// Apple's model on this Mac: its helper and what that said, once asked.
    #[cfg(target_os = "macos")]
    on_device: Option<(std::path::PathBuf, trek_predict::apple::State)>,
    /// The helper is being found (or built) and asked.
    #[cfg(target_os = "macos")]
    looking: bool,
    /// The model made for the source in use, kept so the helper it started stays up.
    made: Mutex<Option<(Source, Arc<dyn Predict>)>>,
}

/// How many of a thread's newest items are read for its last few messages.
const ITEMS_READ: usize = 80;

/// A server's address without its scheme and path (`192.168.1.20:11434`).
fn address(url: &str) -> &str {
    let host = url.split("://").nth(1).unwrap_or(url);
    host.split('/').next().unwrap_or_default()
}

/// Whether `url` is this computer's own address.
fn is_here(url: &str) -> bool {
    let host = address(url);
    let name = match host.rsplit_once(':') {
        Some((name, port)) if port.chars().all(|c| c.is_ascii_digit()) => name,
        _ => host,
    };
    matches!(name, "127.0.0.1" | "localhost" | "[::1]" | "::1")
}

/// A model a local server lists that can write a sentence there: not one the server passes on
/// to run elsewhere (Ollama's hosted models, by what its listing says of them or by their name),
/// and not one that only embeds text.
fn writes_here(server: &str, model: &str) -> bool {
    !trek_predict::local::runs_elsewhere(model)
        && !trek_core::detect::listed_elsewhere(server, model)
        && !model.to_ascii_lowercase().contains("embed")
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
                let url = match self.predicting.served_at.get(id) {
                    Some(url) => url.clone(),
                    None => provider.url(),
                };
                let here = is_here(&url);
                Some(
                    a.models
                        .iter()
                        .filter(|m| writes_here(id, m))
                        .map(move |m| Source::Local {
                            server: id.clone(),
                            name: provider.name.to_string(),
                            model: m.clone(),
                            url: url.clone(),
                            here,
                        }),
                )
            })
            .flatten()
            .collect()
    }

    /// What Settings' switch is about now, on or off: on-device first, else the server's model
    /// it was last set for if that's still served, else the first there is. `None`: nothing
    /// could write a prediction. Turning the switch on says yes to this and nothing else.
    pub fn prediction_offer(&self) -> Option<Source> {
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

    /// Whether the user said yes to predictions from `source` itself. Apple's on-device model
    /// needs no more than the switch not being off. A server's model needs the switch turned on
    /// for that model, and where the server isn't on this computer, for that address too.
    fn allowed(&self, source: &Source) -> bool {
        let general = &self.settings.general;
        match source {
            Source::OnDevice => general.predict_next != Some(false),
            Source::Local { .. } => {
                general.predict_next == Some(true)
                    && general.predict_model == source.key()
                    && source
                        .elsewhere()
                        .is_none_or(|at| general.predict_at.as_deref() == Some(at.as_str()))
            }
        }
    }

    /// Where predictions are written now: on-device where that runs, else the one server's model
    /// the user turned them on for, if it's served just as it was then. `None`: nowhere, and
    /// nothing else is tried in its place (not another model, not another server, and not a
    /// server because the device's own model stopped). Asked on every key, so the common
    /// answers come without listing the servers' models.
    pub fn prediction_source(&self) -> Option<Source> {
        let general = &self.settings.general;
        if general.predict_next == Some(false) {
            return None;
        }
        if self.on_device_ready() {
            return Some(Source::OnDevice);
        }
        if general.predict_next != Some(true) {
            return None;
        }
        let chosen = general.predict_model.as_deref()?;
        self.prediction_models()
            .into_iter()
            .find(|m| m.key().as_deref() == Some(chosen))
            .filter(|m| self.allowed(m))
    }

    /// Settings' switch. On is a yes to what its row offers at that moment and names in its
    /// words (`prediction_offer`): that model, at that address.
    pub fn set_predictions(&mut self, on: bool, cx: &mut Context<Self>) {
        if on {
            let Some(offer) = self.prediction_offer() else {
                return;
            };
            self.settings.general.predict_model = offer.key();
            self.settings.general.predict_at = offer.elsewhere();
        }
        self.settings.general.predict_next = Some(on);
        self.forget_predictor();
        self.save_settings(cx);
    }

    /// Settings' model picker: which server's model the switch is about. With the switch on for
    /// a server's model, one on this computer (or at the address already allowed) takes over at
    /// once. Otherwise the pick only changes what the row names: the switch shows off, and
    /// turning it on is the yes. A yes kept for Apple's model alone is no yes to a server, so it
    /// goes back to unset, which is still on for Apple's model.
    pub fn choose_prediction_model(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(picked) = self
            .prediction_models()
            .into_iter()
            .find(|m| m.key().as_deref() == Some(key))
        else {
            return;
        };
        let on_for_a_server = matches!(self.prediction_source(), Some(Source::Local { .. }));
        let general = &mut self.settings.general;
        let address_allowed = picked
            .elsewhere()
            .is_none_or(|at| general.predict_at.as_deref() == Some(at.as_str()));
        general.predict_model = picked.key();
        if !(on_for_a_server && address_allowed) && general.predict_next == Some(true) {
            general.predict_next = None;
        }
        self.forget_predictor();
        self.save_settings(cx);
    }

    /// With nowhere to write them: why, and what would change it, for Settings (after its own
    /// "Only a model on this computer writes it, and none can yet.").
    pub fn predictions_off_because(&self) -> Option<String> {
        if self.prediction_offer().is_some() {
            return None;
        }
        #[cfg(target_os = "macos")]
        {
            use trek_predict::apple::State;
            let state = match &self.predicting.on_device {
                Some((_, state)) => Some(*state),
                None if self.predicting.looking => None,
                None => Some(State::Missing),
            };
            let why = match state {
                None => t!("predict-why-looking"),
                Some(State::Ready) => String::new(),
                Some(State::Off) => t!("predict-why-off"),
                Some(State::Downloading) => t!("predict-why-downloading"),
                Some(State::Ineligible) => t!("predict-why-ineligible"),
                Some(State::Old) => t!("predict-why-old"),
                Some(State::Missing | State::Unavailable) => t!("predict-why-unavailable"),
            };
            Some(t!("predict-why-or-a-server", why = why))
        }
        #[cfg(not(target_os = "macos"))]
        {
            Some(t!("predict-why-a-server"))
        }
    }

    /// Whether the composer predicts: there's somewhere to write predictions that the user
    /// said yes to. Until they set the switch, that's only Apple's on-device model.
    pub fn predictions_on(&self) -> bool {
        self.prediction_source().is_some()
    }

    /// The model to ask, when the composer predicts.
    pub fn predictor(&self) -> Option<Arc<dyn Predict>> {
        let source = self.prediction_source()?;
        let stand_in = match &source {
            Source::OnDevice => &self.predicting.stand_in,
            Source::Local { .. } => &self.predicting.server_stand_in,
        };
        if let Some(stand_in) = stand_in {
            return Some(stand_in.clone());
        }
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
            Source::Local { url, model, .. } => {
                Arc::new(trek_predict::local::Local::new(url.clone(), model.clone()))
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
    use super::{Source, address, is_here, writes_here};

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
        assert!(writes_here("ollama", "qwen2.5:3b"));
        assert!(!writes_here("ollama", "gpt-oss:120b-cloud"));
        assert!(!writes_here("ollama", "nomic-embed-text:latest"));
    }

    /// A model the server's own listing says it passes on is left out whatever it's called,
    /// and only for the server that said so.
    #[test]
    fn a_model_the_listing_marks_as_run_elsewhere_writes_none() {
        let server = "predicting-test-listing";
        assert!(writes_here(server, "plain-name:latest"));
        trek_core::detect::note_listed_elsewhere(server, vec!["plain-name:latest".into()]);
        assert!(!writes_here(server, "plain-name:latest"));
        assert!(writes_here(server, "kept:3b"));
        assert!(writes_here("predicting-test-other", "plain-name:latest"));
        trek_core::detect::note_listed_elsewhere(server, Vec::new());
        assert!(writes_here(server, "plain-name:latest"));
    }

    #[test]
    fn a_server_elsewhere_is_named_by_its_address() {
        let local = |url: &str, here| Source::Local {
            server: "ollama".into(),
            name: "Ollama".into(),
            model: "small:3b".into(),
            url: url.into(),
            here,
        };
        assert_eq!(address("http://192.0.2.10:11434/v1"), "192.0.2.10:11434");
        assert_eq!(
            address("https://models.example.com/v1"),
            "models.example.com"
        );
        assert_eq!(
            local("http://192.0.2.10:11434/v1", false)
                .elsewhere()
                .as_deref(),
            Some("192.0.2.10:11434")
        );
        assert_eq!(local("http://127.0.0.1:11434/v1", true).elsewhere(), None);
        assert_eq!(Source::OnDevice.elsewhere(), None);
    }
}
