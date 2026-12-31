//! D86: the local AI assistant. A small language model runs on this PC's processor:
//! nothing is sent to the internet except the one-time model download from Settings → AI.
//! Part 1: chat only. The model does not see the company's books yet.

// Model maths and timings are floating point; no money passes through this crate.
#![allow(clippy::float_arithmetic)]

pub mod catalog;
pub mod chat;
pub mod engine;
pub mod figures;
pub mod guide;
pub mod pc;
pub mod phi3;
pub mod store;

use catalog::{Model, Source};
use engine::{Engine, Stats};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;

/// The most lookups the model may make for one question.
pub const MAX_LOOKUPS: usize = 3;
/// The longest answer written under a lookup's table (about 120 words).
pub const AFTER_LOOKUP_TOKENS: usize = 160;

/// A small table shown under the answer: the figures exactly as the books give them.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    pub title: String,
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
    /// A line under the table, e.g. the total.
    pub note: Option<String>,
    /// The Tabrix screen with the full report: (label, path).
    pub link: Option<(String, String)>,
    /// A button that saves something, only when the person clicks it.
    pub action: Option<Action>,
}

/// What a card's button does: the app's normal request, sent by the person's own click with
/// their own sign-in, so the usual permissions, checks and activity log apply.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Action {
    pub label: String,
    /// `POST` to this API path (without `/api`).
    pub path: String,
    pub body: serde_json::Value,
    /// Shown after it is saved, with a link: (label, path).
    pub done: (String, String),
}

/// What a lookup gives back: text for the model, and the table for the person.
#[derive(Debug, Clone)]
pub struct ToolOutput {
    pub for_model: String,
    pub card: Option<Card>,
    /// The whole answer when the card says everything (a how-to guide): shown as it is, and the
    /// model is not asked to write anything more.
    pub final_text: Option<String>,
}

impl ToolOutput {
    /// A refusal or a problem, told to the model so it can explain it.
    pub fn message(text: impl Into<String>) -> ToolOutput {
        ToolOutput { for_model: text.into(), card: None, final_text: None }
    }

    /// A plain fact that is the whole answer ("No draft invoices."): shown at once, without the model.
    pub fn answer(text: impl Into<String>) -> ToolOutput {
        let text = text.into();
        ToolOutput { for_model: text.clone(), card: None, final_text: Some(text) }
    }
}

pub type ToolFuture = std::pin::Pin<Box<dyn std::future::Future<Output = ToolOutput> + Send>>;

/// The lookups the model may ask for. The app implements them; each runs with the permissions
/// of the person asking and only reads.
pub trait Tools: Send + Sync {
    fn run(&self, name: &str, args: &serde_json::Value) -> ToolFuture;
    /// The lookups that exist (the model can only write these names).
    fn names(&self) -> Vec<String> {
        Vec::new()
    }
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("The AI model is not downloaded yet. An administrator can download it under Settings → AI.")]
    NotInstalled,
    #[error("The AI model is being downloaded. Try again when it has finished.")]
    Downloading,
    #[error("The AI model could not be loaded: {0}")]
    Load(String),
    #[error("The assistant stopped with an error: {0}")]
    Generate(String),
    #[error("The download failed: {0}")]
    Download(String),
    #[error("The download was cancelled")]
    Cancelled,
}

/// Sent to the chat window while an answer is written.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Event {
    /// The model is being loaded into memory (first question after starting the app).
    Loading,
    /// Buttons to the screens the answer names: (label, path).
    Links {
        links: Vec<(String, String)>,
    },
    /// An amount in the answer does not match the books (shown under the answer).
    Warning {
        message: String,
    },
    /// Take back the text shown so far for this answer (a lookup follows instead).
    Reset,
    /// The model asked for a lookup (`tool` is its name).
    Looking {
        tool: String,
        args: serde_json::Value,
    },
    /// A lookup's table, shown under the answer.
    Data {
        card: Box<Card>,
    },
    /// The next piece of the answer.
    Text {
        text: String,
    },
    Done {
        tokens: usize,
        seconds: f64,
    },
    Error {
        message: String,
    },
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadStatus {
    pub received: u64,
    pub total: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// The model in use (its id) and its name.
    pub model_id: &'static str,
    pub model: &'static str,
    pub license: &'static str,
    pub size_bytes: u64,
    pub installed: bool,
    pub loaded: bool,
    pub download: Option<DownloadStatus>,
    /// Why the last download failed, until the next one starts.
    pub last_error: Option<String>,
    /// Every size the app offers, and whether it is on this PC.
    pub models: Vec<ModelInfo>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub label: &'static str,
    pub note: &'static str,
    pub size_bytes: u64,
    pub memory_gb: f64,
    /// The specs shown for it.
    pub minimum: &'static str,
    pub recommended: &'static str,
    pub installed: bool,
    /// Where it can be downloaded from ("huggingface", "cloudflare").
    pub sources: Vec<&'static str>,
}

#[derive(Default)]
struct DownloadSlot {
    running: Option<Arc<store::Progress>>,
    last_error: Option<String>,
}

pub struct Assistant {
    root: PathBuf,
    /// The model in use; the loaded engine always belongs to it.
    current: Mutex<Model>,
    engine: Mutex<Option<Engine>>,
    download: Mutex<DownloadSlot>,
}

impl Assistant {
    /// `models_root` is `<data>/models`.
    pub fn new(models_root: PathBuf) -> Arc<Assistant> {
        Arc::new(Assistant {
            root: models_root,
            current: Mutex::new(catalog::DEFAULT),
            engine: Mutex::new(None),
            download: Mutex::new(DownloadSlot::default()),
        })
    }

    fn slot(&self) -> std::sync::MutexGuard<'_, DownloadSlot> {
        self.download.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// The model in use and its folder.
    fn model(&self) -> (Model, PathBuf) {
        let m = *self.current.lock().unwrap_or_else(|p| p.into_inner());
        (m, store::model_dir(&self.root, &m))
    }

    pub fn is_installed(&self, id: &str) -> bool {
        catalog::by_id(id).is_some_and(|m| store::installed(&store::model_dir(&self.root, &m), &m))
    }

    /// Switches to the model `id` (unloading the other one). Refused while a download runs.
    pub fn use_model(&self, id: &str) -> Result<(), Error> {
        let Some(next) = catalog::by_id(id) else { return Err(Error::Load(format!("unknown model {id}"))) };
        let mut current = self.current.lock().unwrap_or_else(|p| p.into_inner());
        if current.id == next.id {
            return Ok(());
        }
        if self.slot().running.is_some() {
            return Err(Error::Downloading);
        }
        *current = next;
        drop(current);
        *self.engine.lock().unwrap_or_else(|p| p.into_inner()) = None;
        tracing::info!(model = next.id, "AI model chosen");
        Ok(())
    }

    pub fn status(&self) -> Status {
        let (model, dir) = self.model();
        let slot = self.slot();
        let loaded = self.engine.try_lock().map(|e| e.is_some()).unwrap_or(true);
        Status {
            model_id: model.id,
            model: model.name,
            license: model.license,
            size_bytes: model.size(),
            installed: slot.running.is_none() && store::installed(&dir, &model),
            loaded,
            download: slot
                .running
                .as_ref()
                .map(|p| DownloadStatus { received: p.received.load(Ordering::Relaxed), total: model.size() }),
            last_error: slot.last_error.clone(),
            models: catalog::ALL
                .iter()
                .map(|m| ModelInfo {
                    id: m.id,
                    name: m.name,
                    label: m.label,
                    note: m.note,
                    size_bytes: m.size(),
                    memory_gb: m.memory_gb,
                    minimum: m.minimum.text,
                    recommended: m.recommended.text,
                    installed: store::installed(&store::model_dir(&self.root, m), m),
                    sources: m.sources(),
                })
                .collect(),
        }
    }

    /// The model chosen (the one a download fetches).
    pub fn current_model(&self) -> Model {
        self.model().0
    }

    /// Starts the download from `source` in the background; the status shows its progress.
    pub fn start_download(self: &Arc<Self>, source: Source) {
        let progress = {
            let mut slot = self.slot();
            if slot.running.is_some() {
                return;
            }
            let p = Arc::new(store::Progress::default());
            slot.running = Some(p.clone());
            slot.last_error = None;
            p
        };
        let me = self.clone();
        let (model, dir) = self.model();
        tokio::spawn(async move {
            let result = store::download(&dir, &model, source, &progress).await;
            let mut slot = me.slot();
            slot.running = None;
            match result {
                Ok(()) => {
                    tracing::info!(model = model.id, "AI model downloaded");
                    // An earlier model of the same id may still be in memory: the next question
                    // loads the new one. (If an answer is being written, it is unloaded when the
                    // app restarts.)
                    if let Ok(mut engine) = me.engine.try_lock() {
                        *engine = None;
                    }
                }
                Err(Error::Cancelled) => {}
                Err(e) => {
                    tracing::warn!(error = %e, "AI model download failed");
                    slot.last_error = Some(e.to_string());
                }
            }
        });
    }

    pub fn cancel_download(&self) {
        if let Some(p) = &self.slot().running {
            p.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Unloads and deletes the model (waits for an answer being written to finish).
    pub fn remove(&self) -> Result<(), Error> {
        if self.slot().running.is_some() {
            return Err(Error::Downloading);
        }
        let mut engine = self.engine.lock().unwrap_or_else(|p| p.into_inner());
        *engine = None;
        store::remove(&self.model().1)
    }

    /// Loads the model and reads the instructions in the background, so the first question
    /// is answered quickly. Does nothing when the model is missing, downloading or busy.
    pub fn warm(self: &Arc<Self>, system: String) {
        let (model, dir) = self.model();
        if self.slot().running.is_some() || !store::installed(&dir, &model) {
            return;
        }
        let me = self.clone();
        tokio::task::spawn_blocking(move || {
            let Ok(mut guard) = me.engine.try_lock() else { return };
            if guard.is_none() {
                let started = std::time::Instant::now();
                match Engine::load(&dir, &model) {
                    Ok(e) => *guard = Some(e),
                    Err(e) => return tracing::warn!(error = %e, "AI model could not be loaded"),
                }
                tracing::info!(ms = started.elapsed().as_millis() as u64, "AI model loaded");
            }
            if let Some(engine) = guard.as_mut() {
                engine.prepare_constraints();
                let started = std::time::Instant::now();
                match engine.prime(&chat::system_turn(&system)) {
                    Ok(()) => tracing::info!(ms = started.elapsed().as_millis() as u64, "AI instructions read"),
                    Err(e) => tracing::warn!(error = %e, "AI instructions could not be read"),
                }
            }
        });
    }

    /// Writes the answer to the chat, sending its pieces to `tx`. The model may first ask for
    /// up to `MAX_LOOKUPS` lookups, which `tools` runs on the books (as the person asking); the
    /// person sees each lookup's table. Model work runs on a blocking thread, one answer at a
    /// time (a second chat waits). Stops early when `tx` is closed.
    pub async fn answer(
        self: &Arc<Self>,
        system: String,
        messages: Vec<chat::Message>,
        tools: Arc<dyn Tools>,
        // A lookup already chosen for the question (by the app's rules): it runs at once and the
        // model's first pass is skipped.
        first: Option<(String, serde_json::Value)>,
        tx: mpsc::Sender<Event>,
    ) {
        let started = std::time::Instant::now();
        let tool_names = tools.names();
        let mut pending = first.map(|(name, args)| {
            format!(
                "<tool_call>
{}
</tool_call>",
                serde_json::json!({ "name": name, "arguments": args })
            )
        });
        let mut steps: Vec<chat::Step> = Vec::new();
        let mut tokens = 0usize;
        let question = messages.last().map(|m| m.content.clone()).unwrap_or_default();
        let mut linked_paths: Vec<String> = Vec::new();
        let mut facts: Vec<String> = Vec::new();
        // "Delete / post / pay / void …": the honest answer at once; the model is not asked.
        // "What will my profit be next year?": an honest answer, never this year's figures.
        let canned = if chat::asks_for_a_change_it_cannot_make(&question) {
            Some(chat::CANNOT_CHANGE)
        } else if chat::asks_for_a_forecast(&question) {
            Some(chat::CANNOT_FORECAST)
        } else {
            None
        };
        if let Some(text) = canned {
            let _ = tx.send(Event::Text { text: text.into() }).await;
            let _ = tx.send(Event::Done { tokens: 0, seconds: 0.0 }).await;
            return;
        }
        let outcome: Result<(), Error> = async {
            for round in 0..=MAX_LOOKUPS {
                let (me, system, messages, so_far, out) =
                    (self.clone(), system.clone(), messages.clone(), steps.clone(), tx.clone());
                let names = tool_names.clone();
                let (text, streamed, stats) = match pending.take() {
                    Some(call) => (call, false, Stats::default()),
                    None => tokio::task::spawn_blocking(move || me.round(&system, &messages, &so_far, &names, &out))
                        .await
                        .map_err(|e| Error::Generate(e.to_string()))??,
                };
                tokens += stats.answer_tokens;
                tracing::info!(
                    round,
                    prompt_tokens = stats.prompt_tokens,
                    answer_tokens = stats.answer_tokens,
                    prompt_ms = stats.prompt_ms as u64,
                    answer_ms = stats.answer_ms as u64,
                    "AI step"
                );
                if streamed {
                    // The model must never say it saved something: only a click on a card does.
                    // The model must never say it changed something it cannot change: its text is
                    // taken back and replaced with the truth. (A prepared card says itself that
                    // nothing is saved until the click.)
                    let prepared = steps.iter().any(|s| s.call.contains("prepare_new_"));
                    // The internal names of lookups ("prepare_new_customer") are never shown: such
                    // an answer describes the app's insides, not its screens.
                    if let Some(tool) = chat::names_a_tool(&text, &tool_names) {
                        tracing::info!(tool, "AI answer named an internal lookup; replaced");
                        let _ = tx.send(Event::Reset).await;
                        let _ = tx.send(Event::Text { text: chat::help_for(tool).into() }).await;
                        let _ = tx
                            .send(Event::Done { tokens, seconds: started.elapsed().as_millis() as f64 / 1000.0 })
                            .await;
                        return Ok(());
                    }
                    if !prepared && chat::claims_a_change(&question, &text) {
                        tracing::info!("AI answer claimed a change it cannot make; replaced");
                        let _ = tx.send(Event::Reset).await;
                        let _ = tx.send(Event::Text { text: chat::CANNOT_CHANGE.into() }).await;
                        let _ = tx
                            .send(Event::Done { tokens, seconds: started.elapsed().as_millis() as f64 / 1000.0 })
                            .await;
                        return Ok(());
                    }
                    // Buttons to the screens the answer names, unless a card already links there.
                    let linked: Vec<String> = linked_paths.clone();
                    let links: Vec<(String, String)> =
                        chat::screen_links(&text).into_iter().filter(|l| !linked.contains(&l.1)).collect();
                    if !links.is_empty() {
                        let _ = tx.send(Event::Links { links }).await;
                    }
                    // A mistyped or invented amount gets a warning; the tables are exact.
                    let sources: Vec<String> =
                        steps.iter().map(|s| s.response.clone()).chain(facts.iter().cloned()).collect();
                    let bad = figures::suspicious(&text, &sources);
                    if !bad.is_empty() {
                        tracing::info!(count = bad.len(), "AI answer had figures that do not match the books");
                        let message = format!(
                            "Check {} against the table: {} not what the books show.",
                            bad.join(", "),
                            if bad.len() == 1 { "it is" } else { "they are" }
                        );
                        let _ = tx.send(Event::Warning { message }).await;
                    }
                    return Ok(());
                }
                // A request that cannot be read, the same lookup again, or too many lookups:
                // a short honest answer instead of going round in circles.
                let call = chat::tool_call(&text);
                let repeated =
                    call.as_ref().is_some_and(|c| steps.iter().any(|s| chat::tool_call(&s.call).as_ref() == Some(c)));
                let Some((name, args)) = call.filter(|_| !repeated && round < MAX_LOOKUPS) else {
                    tracing::debug!(round, repeated, raw = %text, "AI lookup request could not be read");
                    let _ = tx.send(Event::Reset).await;
                    let _ = tx.send(Event::Text { text: chat::COULD_NOT_FIND.into() }).await;
                    return Ok(());
                };
                let _ = tx.send(Event::Looking { tool: name.clone(), args: args.clone() }).await;
                let output = tools.run(&name, &args).await;
                tracing::info!(tool = %name, "AI lookup");
                if let Some(card) = output.card {
                    // What the table shows is what the answer's figures are checked against.
                    facts.push(format!(
                        "{} {}",
                        card.rows.iter().flatten().cloned().collect::<Vec<_>>().join(" "),
                        card.note.clone().unwrap_or_default()
                    ));
                    if let Some(link) = &card.link {
                        linked_paths.push(link.1.clone());
                    }
                    let _ = tx.send(Event::Data { card: Box::new(card) }).await;
                }
                if let Some(answer) = output.final_text {
                    let _ = tx.send(Event::Text { text: answer }).await;
                    return Ok(());
                }
                steps.push(chat::Step { call: text, response: output.for_model });
            }
            Ok(())
        }
        .await;
        let event = match outcome {
            Ok(()) => Event::Done { tokens, seconds: started.elapsed().as_millis() as f64 / 1000.0 },
            Err(e) => Event::Error { message: e.to_string() },
        };
        let _ = tx.send(event).await;
    }

    /// One pass of the model. Text is streamed to the person as it comes, except while it may
    /// still be a lookup request (`<tool_call>…`), which is held back and returned instead.
    /// Returns the text, whether it was streamed, and the timings.
    /// Lets the model choose one of `options` after reading `prompt` (a whole ChatML prompt):
    /// see `Engine::pick`. Waits while a chat answer is being written.
    pub async fn pick(
        self: &Arc<Self>,
        prompt: String,
        options: Vec<String>,
        note_then: Option<String>,
    ) -> Result<(Option<usize>, String), Error> {
        let me = self.clone();
        tokio::task::spawn_blocking(move || {
            if me.slot().running.is_some() {
                return Err(Error::Downloading);
            }
            let mut guard = me.engine.lock().unwrap_or_else(|p| p.into_inner());
            if guard.is_none() {
                let (model, dir) = me.model();
                if !store::installed(&dir, &model) {
                    return Err(Error::NotInstalled);
                }
                *guard = Some(Engine::load(&dir, &model)?);
            }
            let engine = guard.as_mut().ok_or_else(|| Error::Load("not loaded".into()))?;
            let (choice, note, stats) = engine.pick(&prompt, &options, note_then.as_deref())?;
            tracing::info!(
                prompt_tokens = stats.prompt_tokens,
                answer_tokens = stats.answer_tokens,
                prompt_ms = stats.prompt_ms as u64,
                answer_ms = stats.answer_ms as u64,
                "AI pick"
            );
            Ok((choice, note))
        })
        .await
        .map_err(|e| Error::Generate(e.to_string()))?
    }

    fn round(
        &self,
        system: &str,
        messages: &[chat::Message],
        steps: &[chat::Step],
        tool_names: &[String],
        tx: &mpsc::Sender<Event>,
    ) -> Result<(String, bool, Stats), Error> {
        if self.slot().running.is_some() {
            return Err(Error::Downloading);
        }
        let mut guard = self.engine.lock().unwrap_or_else(|p| p.into_inner());
        if guard.is_none() {
            let (model, dir) = self.model();
            if !store::installed(&dir, &model) {
                return Err(Error::NotInstalled);
            }
            let _ = tx.blocking_send(Event::Loading);
            let started = std::time::Instant::now();
            *guard = Some(Engine::load(&dir, &model)?);
            tracing::info!(ms = started.elapsed().as_millis() as u64, "AI model loaded");
        }
        let engine = guard.as_mut().ok_or_else(|| Error::Load("not loaded".into()))?;
        let prompt = chat::prompt(system, messages, steps, |p| {
            engine.count_tokens(p).is_ok_and(|n| n <= engine::MAX_PROMPT_TOKENS)
        });
        let seed =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
        // After a lookup the answer is one or two sentences over a table: a short cap stops
        // rambling and saves time. Plain questions may need a longer answer.
        let max_tokens = if steps.is_empty() { engine::MAX_ANSWER_TOKENS } else { AFTER_LOOKUP_TOKENS };
        let mut text = String::new();
        let mut shown = 0usize;
        let mut holding = true;
        let stats =
            engine.generate(Some(&chat::system_turn(system)), &prompt, max_tokens, seed, tool_names, |piece| {
                text.push_str(piece);
                if !holding && chat::contains_call_start(&text) {
                    // The model "thought aloud" (or wrote its request out as text) and then asked
                    // for a lookup after all: the chat takes back what was shown, and the
                    // request is held like any other.
                    holding = true;
                    let _ = tx.blocking_send(Event::Reset);
                }
                if holding {
                    if chat::may_be_tool_call(&text) || chat::contains_call_start(&text) {
                        // A complete lookup request: no need to let the model go on.
                        let complete = text.contains("</tool_call>")
                            || (!text.contains("<tool_call>") && chat::tool_call(&text).is_some());
                        return !complete;
                    }
                    holding = false;
                }
                let new = text.get(shown..).unwrap_or_default().to_string();
                shown = text.len();
                tx.blocking_send(Event::Text { text: new }).is_ok()
            })?;
        Ok((text, !holding, stats))
    }
}
