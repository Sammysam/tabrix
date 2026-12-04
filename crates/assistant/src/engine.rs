//! Runs the model on this PC's processor with candle. One `Engine` answers one question at a
//! time; the caller keeps it behind a lock and calls it from a blocking thread.

use crate::catalog::Model;
use crate::phi3::ModelWeights;
use crate::Error;
use candle_core::{DType, Device, Tensor};
use candle_transformers::generation::{LogitsProcessor, Sampling};
use candle_transformers::utils::apply_repeat_penalty;
use std::path::Path;
use tokenizers::Tokenizer;

/// The longest prompt the engine accepts, in tokens; older chat turns are dropped first.
pub const MAX_PROMPT_TOKENS: usize = 3_000;
/// The longest answer, in tokens (about 600 words).
pub const MAX_ANSWER_TOKENS: usize = 800;
const REPEAT_PENALTY: f32 = 1.1;
/// A ChatML end marker the trained model may still write as plain text; never shown.
pub const STOP_TEXT: &str = "<|im_end|>";

/// How much of `text` may be shown: everything before `STOP_TEXT`, and never a tail that could be
/// the start of it. The bool says whether the stop marker was reached.
pub fn visible_part(text: &str) -> (&str, bool) {
    if let Some(at) = text.find(STOP_TEXT) {
        return (&text[..at], true);
    }
    let keep =
        (1..STOP_TEXT.len()).rev().find(|&n| text.ends_with(&STOP_TEXT[..n])).map_or(text.len(), |n| text.len() - n);
    (&text[..keep], false)
}
const REPEAT_WINDOW: usize = 64;

pub struct Engine {
    /// The loaded model with an empty cache.
    model: ModelWeights,
    /// The model after it has read a fixed beginning (the instructions), so each question only
    /// has to read what follows. Snapshots are cheap: the cache's tensors are shared, not copied.
    primed: Option<(Vec<u32>, ModelWeights)>,
    tokenizer: Tokenizer,
    device: Device,
    stop: Vec<u32>,
    /// Each token's text, made the first time a lookup name has to be constrained.
    token_text: Option<Vec<String>>,
}

/// The longest note `pick` lets the model write before it chooses.
const NOTE_TOKENS: usize = 12;

/// What the engine did, for the speed check and the log (never the text itself).
#[derive(Debug, Clone, Copy, Default)]
pub struct Stats {
    pub prompt_tokens: usize,
    pub answer_tokens: usize,
    pub prompt_ms: u128,
    pub answer_ms: u128,
}

impl Engine {
    /// Loads the model's files from `dir` (checked by `store` beforehand).
    pub fn load(dir: &Path, model: &Model) -> Result<Engine, Error> {
        let device = Device::Cpu;
        let weights = dir.join(model.weights().name);
        let mut file = std::fs::File::open(&weights).map_err(|e| Error::Load(e.to_string()))?;
        let content = candle_core::quantized::gguf_file::Content::read(&mut file)
            .map_err(|e| Error::Load(format!("model file: {e}")))?;
        let model_weights =
            ModelWeights::from_gguf(content, &mut file, &device).map_err(|e| Error::Load(e.to_string()))?;
        let tokenizer = Tokenizer::from_file(dir.join(model.tokenizer().name))
            .map_err(|e| Error::Load(format!("tokenizer: {e}")))?;
        // Phi-4-mini's end of a turn; "<|im_end|>" (the training examples' old ChatML marker,
        // plain text for this tokenizer) is also caught as text by `generate` (STOP_TEXT).
        let stop = ["<|im_end|>", "<|end|>", "<|endoftext|>"]
            .iter()
            .filter_map(|t| tokenizer.token_to_id(t))
            .collect::<Vec<_>>();
        if stop.is_empty() {
            return Err(Error::Load("the tokenizer has no end-of-answer token".into()));
        }
        Ok(Engine { model: model_weights, primed: None, tokenizer, device, stop, token_text: None })
    }

    /// Number of tokens `text` takes (special tokens such as `<|user|>` count as one).
    pub fn count_tokens(&self, text: &str) -> Result<usize, Error> {
        Ok(self.tokenizer.encode(text, false).map_err(|e| Error::Generate(e.to_string()))?.len())
    }

    fn encode(&self, text: &str) -> Result<Vec<u32>, Error> {
        Ok(self.tokenizer.encode(text, false).map_err(|e| Error::Generate(e.to_string()))?.get_ids().to_vec())
    }

    /// Reads `prefix` once and keeps the result, unless it is already the kept one.
    pub fn prime(&mut self, prefix: &str) -> Result<(), Error> {
        let ids = self.encode(prefix)?;
        if ids.is_empty() || self.primed.as_ref().is_some_and(|(p, _)| *p == ids) {
            return Ok(());
        }
        let mut m = self.model.clone();
        m.clear_kv_cache();
        let input = Tensor::new(ids.as_slice(), &self.device)
            .and_then(|t| t.unsqueeze(0))
            .map_err(|e| Error::Generate(e.to_string()))?;
        m.forward(&input, 0).map_err(|e| Error::Generate(e.to_string()))?;
        self.primed = Some((ids, m));
        Ok(())
    }

    /// Continues `prompt` and hands every new piece of text to `emit`. Stops at the model's
    /// end-of-answer token, after `max_tokens`, or as soon as `emit` returns false (the person
    /// closed the chat or pressed Stop).
    pub fn generate(
        &mut self,
        prefix: Option<&str>,
        prompt: &str,
        max_tokens: usize,
        seed: u64,
        // The lookups that exist: while the model writes a lookup's name, only tokens that keep
        // it on the way to one of these can be chosen, so it cannot invent one.
        tool_names: &[String],
        mut emit: impl FnMut(&str) -> bool,
    ) -> Result<Stats, Error> {
        let fail = |e: candle_core::Error| Error::Generate(e.to_string());
        if let Some(prefix) = prefix {
            self.prime(prefix)?;
        }
        let prompt_ids = self.encode(prompt)?;
        if prompt_ids.is_empty() {
            return Err(Error::Generate("empty prompt".into()));
        }
        // Start from the kept state when the prompt begins with what it has read.
        let (mut model, done) = match &self.primed {
            Some((ids, m)) if prompt_ids.len() > ids.len() && prompt_ids.starts_with(ids) => (m.clone(), ids.len()),
            _ => {
                let mut m = self.model.clone();
                m.clear_kv_cache();
                (m, 0)
            }
        };
        // Settings for short, steady answers: temperature 0.7, top-p 0.8, top-k 20.
        let mut sampler =
            LogitsProcessor::from_sampling(seed, Sampling::TopKThenTopP { k: 20, p: 0.8, temperature: 0.7 });
        let mut stats = Stats { prompt_tokens: prompt_ids.len() - done, ..Stats::default() };

        let started = std::time::Instant::now();
        let input = Tensor::new(&prompt_ids[done..], &self.device).and_then(|t| t.unsqueeze(0)).map_err(fail)?;
        let mut logits = model.forward(&input, done).and_then(|l| l.squeeze(0)).map_err(fail)?;
        stats.prompt_ms = started.elapsed().as_millis();

        let started = std::time::Instant::now();
        let mut answer: Vec<u32> = Vec::new();
        let mut shown = 0usize;
        let mut so_far = String::new();
        while answer.len() < max_tokens {
            let logits_f32 = logits.to_dtype(DType::F32).map_err(fail)?;
            let start = answer.len().saturating_sub(REPEAT_WINDOW);
            let logits_f32 = if answer.is_empty() {
                logits_f32
            } else {
                apply_repeat_penalty(&logits_f32, REPEAT_PENALTY, &answer[start..]).map_err(fail)?
            };
            let logits_f32 = match (tool_names.is_empty(), name_in_progress(&so_far)) {
                (false, Some(partial)) => self.only_tool_names(&logits_f32, &partial, tool_names).map_err(fail)?,
                _ => logits_f32,
            };
            let next = sampler.sample(&logits_f32).map_err(fail)?;
            if self.stop.contains(&next) {
                break;
            }
            answer.push(next);
            // Decode everything so far and send only what is new; wait while the last token is
            // half of a character (shown as U+FFFD).
            let full = self.tokenizer.decode(&answer, false).map_err(|e| Error::Generate(e.to_string()))?;
            let (text, finished) = visible_part(&full);
            so_far = text.to_string();
            if !text.ends_with('\u{FFFD}') {
                if let Some(piece) = text.get(shown..).filter(|p| !p.is_empty()) {
                    shown = text.len();
                    if !emit(piece) {
                        break;
                    }
                }
            }
            if finished {
                break;
            }
            let input = Tensor::new(&[next], &self.device).and_then(|t| t.unsqueeze(0)).map_err(fail)?;
            logits =
                model.forward(&input, prompt_ids.len() + answer.len() - 1).and_then(|l| l.squeeze(0)).map_err(fail)?;
        }
        stats.answer_tokens = answer.len();
        stats.answer_ms = started.elapsed().as_millis();
        Ok(stats)
    }

    /// Reads `prompt` and picks one of `options` by greedy decoding that may only write one of
    /// them: at each step only the tokens that continue some option can be chosen, and the
    /// model's most likely one is taken. It decides only where options differ; once one option
    /// is left it is the answer. None when no option can be written with the tokens available.
    ///
    /// With `note_then`, the model first writes a short free note (up to a line, most likely
    /// words only); then `note_then` (e.g. "\nOption: ") is read and the choice follows. Small
    /// models choose better after naming what they see. Returns the note too.
    pub fn pick(
        &mut self,
        prompt: &str,
        options: &[String],
        note_then: Option<&str>,
    ) -> Result<(Option<usize>, String, Stats), Error> {
        let fail = |e: candle_core::Error| Error::Generate(e.to_string());
        self.prepare_constraints();
        let prompt_ids = self.encode(prompt)?;
        if prompt_ids.is_empty() || options.is_empty() {
            return Ok((None, String::new(), Stats::default()));
        }
        let mut stats = Stats { prompt_tokens: prompt_ids.len(), ..Stats::default() };
        let mut model = self.model.clone();
        model.clear_kv_cache();
        let started = std::time::Instant::now();
        let input = Tensor::new(prompt_ids.as_slice(), &self.device).and_then(|t| t.unsqueeze(0)).map_err(fail)?;
        let mut logits = model.forward(&input, 0).and_then(|l| l.squeeze(0)).map_err(fail)?;
        stats.prompt_ms = started.elapsed().as_millis();
        let started = std::time::Instant::now();
        let mut pos = prompt_ids.len();
        let mut note = String::new();
        if let Some(then) = note_then {
            let mut ids: Vec<u32> = Vec::new();
            while ids.len() < NOTE_TOKENS {
                let values = logits.to_dtype(DType::F32).and_then(|l| l.to_vec1::<f32>()).map_err(fail)?;
                let next = values.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map_or(0, |(i, _)| i as u32);
                let text = self.tokenizer.decode(&[next], false).unwrap_or_default();
                if self.stop.contains(&next) || text.contains('\n') {
                    break;
                }
                ids.push(next);
                // A few words are enough: stop at the end of the first phrase, or when the model
                // starts on the option itself.
                let so_far = self.tokenizer.decode(&ids, false).unwrap_or_default();
                if so_far.contains("Option") {
                    ids.pop();
                    break;
                }
                if so_far.trim_end().ends_with(['.', ',', ';']) && ids.len() > 1 {
                    break;
                }
                let input = Tensor::new(&[next], &self.device).and_then(|t| t.unsqueeze(0)).map_err(fail)?;
                logits = model.forward(&input, pos).and_then(|l| l.squeeze(0)).map_err(fail)?;
                pos += 1;
            }
            note = self.tokenizer.decode(&ids, false).unwrap_or_default().trim().to_string();
            stats.answer_tokens += ids.len();
            let tail = self.encode(then)?;
            if !tail.is_empty() {
                let input = Tensor::new(tail.as_slice(), &self.device).and_then(|t| t.unsqueeze(0)).map_err(fail)?;
                logits = model.forward(&input, pos).and_then(|l| l.squeeze(0)).map_err(fail)?;
                pos += tail.len();
            }
        }
        let mut written = String::new();
        let chosen_from = stats.answer_tokens;
        let result = loop {
            let left: Vec<(usize, &str)> = options
                .iter()
                .enumerate()
                .filter_map(|(i, o)| o.strip_prefix(written.as_str()).map(|r| (i, r)))
                .collect();
            match left.as_slice() {
                [] => break None,
                [(only, _)] => break Some(*only),
                _ => {}
            }
            if stats.answer_tokens - chosen_from >= 64 {
                break None;
            }
            let complete = left.iter().find(|(_, r)| r.is_empty()).map(|(i, _)| *i);
            let values = logits.to_dtype(DType::F32).and_then(|l| l.to_vec1::<f32>()).map_err(fail)?;
            let Some(texts) = self.token_text.as_ref() else { break None };
            let mut best: Option<(u32, f32)> = None;
            for (id, v) in values.iter().enumerate() {
                let id = id as u32;
                let ok = if self.stop.contains(&id) {
                    complete.is_some()
                } else {
                    texts.get(id as usize).is_some_and(|t| {
                        !t.is_empty() && left.iter().any(|(_, r)| !r.is_empty() && r.starts_with(t.as_str()))
                    })
                };
                if ok && best.is_none_or(|(_, b)| *v > b) {
                    best = Some((id, *v));
                }
            }
            let Some((next, _)) = best else { break None };
            if self.stop.contains(&next) {
                break complete;
            }
            written.push_str(&texts[next as usize]);
            stats.answer_tokens += 1;
            let input = Tensor::new(&[next], &self.device).and_then(|t| t.unsqueeze(0)).map_err(fail)?;
            logits = model.forward(&input, pos).and_then(|l| l.squeeze(0)).map_err(fail)?;
            pos += 1;
        };
        stats.answer_ms = started.elapsed().as_millis();
        Ok((result, note, stats))
    }

    /// Keeps only the tokens that continue `partial` towards one of `names` (or close the name
    /// with a quote once it is complete). When nothing would be left, nothing is masked.
    /// Makes the token table used to constrain lookup names (about a second, once; done while
    /// the model warms up, so no answer waits for it).
    pub fn prepare_constraints(&mut self) {
        if self.token_text.is_none() {
            let size = self.tokenizer.get_vocab_size(true);
            let texts: Vec<String> =
                (0..size as u32).map(|id| self.tokenizer.decode(&[id], false).unwrap_or_default()).collect();
            self.token_text = Some(texts);
        }
    }

    fn only_tool_names(&mut self, logits: &Tensor, partial: &str, names: &[String]) -> candle_core::Result<Tensor> {
        self.prepare_constraints();
        let Some(texts) = self.token_text.as_ref() else { return Ok(logits.clone()) };
        let remaining: Vec<&str> = names.iter().filter_map(|n| n.strip_prefix(partial)).collect();
        if remaining.is_empty() {
            return Ok(logits.clone());
        }
        let allowed = |t: &str| {
            !t.is_empty()
                && remaining.iter().any(|r| {
                    (!r.is_empty() && r.starts_with(t)) || t.strip_prefix(r).is_some_and(|after| after.starts_with('"'))
                })
        };
        let mut values = logits.to_vec1::<f32>()?;
        let mut kept = 0usize;
        for (id, v) in values.iter_mut().enumerate() {
            if texts.get(id).is_some_and(|t| allowed(t)) {
                kept += 1;
            } else {
                *v = f32::NEG_INFINITY;
            }
        }
        if kept == 0 {
            return Ok(logits.clone());
        }
        Tensor::new(values, logits.device())
    }
}

/// While a lookup request's name is being written (`{"name": "cust`), the part written so far.
pub fn name_in_progress(text: &str) -> Option<String> {
    let start = text.rfind("<tool_call>").map_or_else(|| text.find('{'), Some)?;
    let call = &text[start..];
    let at = call.rfind("\"name\"")?;
    let rest = call[at + 6..].trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?;
    (!rest.contains('"')).then(|| rest.to_string())
}

#[cfg(test)]
mod tests {
    use super::{name_in_progress, visible_part};

    #[test]
    fn stops_at_the_trained_end_marker_and_hides_its_start() {
        assert_eq!(visible_part("Hello<|im_end|>more"), ("Hello", true));
        assert_eq!(visible_part("Hello<|im_"), ("Hello", false));
        assert_eq!(visible_part("Hello <"), ("Hello ", false));
        assert_eq!(visible_part("Hello"), ("Hello", false));
    }

    #[test]
    fn notices_a_lookup_name_being_written() {
        assert_eq!(name_in_progress("<tool_call>\n{\"name\": \"cust"), Some("cust".into()));
        assert_eq!(name_in_progress("<tool_call>\n{\"name\": \""), Some(String::new()));
        assert_eq!(
            name_in_progress("<tool_call>\n{\"name\": \"customer_balances\", \"arguments\": {\"customer\": \"La"),
            None
        );
        assert_eq!(name_in_progress("The name of the customer is"), None);
    }
}
