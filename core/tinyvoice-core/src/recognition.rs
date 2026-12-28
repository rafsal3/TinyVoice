//! Single-language TinyASR v10 decoding and transcript reconciliation.
use crate::catalog::Catalog;
use crate::ipc::LanguageModelSpec;
use crate::mixed::{self, MIN_FINAL_VOICED_SAMPLES, SegmentEvent, VadSegmenter};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use tinyasr::{Event, Models, Options, Session, Transcription, Vad, Word};

pub const SAMPLE_RATE: usize = 16_000;
pub const LIVE_MAX_SAMPLES: usize = 600 * SAMPLE_RATE;

#[derive(Debug)]
pub enum DecodeError {
    Engine(String),
    Unavailable(String),
    InvalidAudio,
    TooLong,
    Canceled,
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Engine(message) => write!(f, "TinyASR: {message}"),
            Self::Unavailable(message) => write!(f, "TinyASR unavailable: {message}"),
            Self::InvalidAudio => write!(
                f,
                "audio must be finite mono 16 kHz samples in [-1, 1], in chunks of at most one second"
            ),
            Self::TooLong => write!(f, "dictation exceeds the 10-minute limit"),
            Self::Canceled => write!(f, "dictation canceled"),
        }
    }
}

impl Error for DecodeError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateKind {
    Commit,
    Partial,
    Replace,
    Final,
}

#[derive(Default, Debug, Clone)]
pub struct TranscriptState {
    committed: String,
    tentative: String,
}

impl TranscriptState {
    pub fn committed(&self) -> &str {
        &self.committed
    }

    pub fn tentative(&self) -> &str {
        &self.tentative
    }

    pub fn display(&self) -> String {
        format!("{}{}", self.committed, self.tentative)
    }

    pub fn apply(&mut self, event: Event) -> Option<UpdateKind> {
        match event {
            Event::Commit(words) => {
                append_words(&mut self.committed, &words, false);
                self.tentative.clear();
                Some(UpdateKind::Commit)
            }
            Event::Replace(words) => {
                self.committed.clear();
                append_words(&mut self.committed, &words, false);
                self.tentative.clear();
                Some(UpdateKind::Replace)
            }
            Event::Partial { open, tail } => {
                self.tentative.clear();
                append_words(&mut self.tentative, &open, !self.committed.is_empty());
                append_words(&mut self.tentative, &tail, !self.committed.is_empty());
                Some(UpdateKind::Partial)
            }
            Event::Eou { .. } => None,
        }
    }

    pub fn finish(&mut self) -> &str {
        self.tentative.clear();
        &self.committed
    }
}

pub(crate) fn append_words(out: &mut String, words: &[Word], has_prefix: bool) {
    for word in words {
        if (has_prefix || !out.is_empty()) && !word.join {
            out.push(' ');
        }
        out.push_str(&word.text);
    }
}

pub(crate) fn check_chunk(chunk: &[f32]) -> Result<(), DecodeError> {
    if chunk.len() > SAMPLE_RATE
        || chunk
            .iter()
            .any(|sample| !sample.is_finite() || !(-1.0..=1.0).contains(sample))
    {
        return Err(DecodeError::InvalidAudio);
    }
    Ok(())
}

fn is_canceled(flag: Option<&AtomicBool>) -> bool {
    flag.is_some_and(|flag| flag.load(Ordering::Acquire))
}

/// Decode a bounded stream. The caller owns capture and supplies one-second-or-smaller chunks.
/// It must check `Canceled` before any external text insertion.
pub fn decode_live<I, F>(
    model_path: &Path,
    vad_path: &Path,
    lang: &str,
    chunks: I,
    cancel: Option<&AtomicBool>,
    mut on_update: F,
) -> Result<String, DecodeError>
where
    I: IntoIterator<Item = Vec<f32>>,
    F: FnMut(UpdateKind, &TranscriptState),
{
    let mut models =
        Models::load_file(model_path, vad_path).map_err(|e| DecodeError::Engine(e.into()))?;
    models.set_threads(4);
    if is_canceled(cancel) {
        return Err(DecodeError::Canceled);
    }
    let mut session =
        Session::new(&models, lang, Options::default()).map_err(DecodeError::Engine)?;
    let mut transcript = TranscriptState::default();
    let mut total = 0usize;
    for chunk in chunks {
        if is_canceled(cancel) {
            return Err(DecodeError::Canceled);
        }
        check_chunk(&chunk)?;
        total = total.checked_add(chunk.len()).ok_or(DecodeError::TooLong)?;
        if total > LIVE_MAX_SAMPLES {
            return Err(DecodeError::TooLong);
        }
        for event in session.push(&chunk) {
            if let Some(kind) = transcript.apply(event) {
                on_update(kind, &transcript);
            }
        }
    }
    if is_canceled(cancel) {
        return Err(DecodeError::Canceled);
    }
    for event in session.finish() {
        if let Some(kind) = transcript.apply(event) {
            on_update(kind, &transcript);
        }
    }
    if is_canceled(cancel) {
        return Err(DecodeError::Canceled);
    }
    transcript.finish();
    on_update(UpdateKind::Final, &transcript);
    Ok(transcript.committed().to_owned())
}

/// Chunked full-context file decoding. Source file conversion and cancellation remain with the platform adapter.
pub fn decode_file<I>(
    model_path: &Path,
    vad_path: &Path,
    lang: &str,
    chunks: I,
    cancel: Option<&AtomicBool>,
) -> Result<String, DecodeError>
where
    I: IntoIterator<Item = Vec<f32>>,
{
    decode_file_with_progress(model_path, vad_path, lang, chunks, 0, cancel, |_| {})
}

/// Chunked full-context file decoding with monotonic `[0.0, 1.0]` progress updates.
/// When `total_samples` is 0, progress falls back to the ratio of decoded position to pushed duration.
pub fn decode_file_with_progress<I, F>(
    model_path: &Path,
    vad_path: &Path,
    lang: &str,
    chunks: I,
    total_samples: usize,
    cancel: Option<&AtomicBool>,
    mut on_progress: F,
) -> Result<String, DecodeError>
where
    I: IntoIterator<Item = Vec<f32>>,
    F: FnMut(f32),
{
    let mut models =
        Models::load_file(model_path, vad_path).map_err(|e| DecodeError::Engine(e.into()))?;
    models.set_threads(4);
    let mut file =
        Transcription::new(&models, lang, tinyasr::DEFAULT_BEAM).map_err(DecodeError::Engine)?;
    let mut transcript = String::new();
    let expected_secs = if total_samples > 0 {
        total_samples as f32 / SAMPLE_RATE as f32
    } else {
        0.0
    };
    let mut last_progress = 0.0f32;
    let mut report = |position: f32, pushed_duration: f32| {
        let denom = if expected_secs > 0.0 {
            expected_secs
        } else {
            pushed_duration
        };
        if denom > 0.0 {
            let value = (position / denom).clamp(last_progress, 1.0);
            if value > last_progress {
                last_progress = value;
                on_progress(last_progress);
            }
        }
    };
    for chunk in chunks {
        if is_canceled(cancel) {
            return Err(DecodeError::Canceled);
        }
        check_chunk(&chunk)?;
        file.push(&chunk);
        while let Some(words) = file.next() {
            if is_canceled(cancel) {
                return Err(DecodeError::Canceled);
            }
            append_words(&mut transcript, &words, false);
            report(file.position(), file.duration());
        }
    }
    if is_canceled(cancel) {
        return Err(DecodeError::Canceled);
    }
    file.finish();
    while let Some(words) = file.next() {
        if is_canceled(cancel) {
            return Err(DecodeError::Canceled);
        }
        append_words(&mut transcript, &words, false);
        report(file.position(), file.duration());
    }
    if last_progress < 1.0 {
        on_progress(1.0);
    }
    Ok(transcript)
}

/// Model path bundle for one candidate language in mixed-language file transcription.
#[derive(Debug, Clone)]
pub struct MixedModelRef<'a> {
    pub model_path: &'a Path,
    pub vad_path: &'a Path,
    pub lang: &'a str,
}

/// Mixed-language chunked full-context file decoding with monotonic `[0.0, 1.0]` progress updates.
///
/// Deduplicates models by `(model_path, vad_path)` so selecting two languages from the same pack
/// loads that `.tzf` file only once. Falls back directly to `decode_file_with_progress` when only
/// one unique language is provided.
pub fn decode_file_mixed_with_progress<I, F>(
    specs: &[MixedModelRef<'_>],
    lid_path: &Path,
    chunks: I,
    total_samples: usize,
    cancel: Option<&AtomicBool>,
    mut on_progress: F,
) -> Result<String, DecodeError>
where
    I: IntoIterator<Item = Vec<f32>>,
    F: FnMut(f32),
{
    let unique = mixed::dedup_by_lang(specs.to_vec(), |spec| spec.lang);
    let Some(primary) = unique.first() else {
        return Err(DecodeError::Unavailable(
            "at least one language model is required".into(),
        ));
    };
    if unique.len() == 1 {
        return decode_file_with_progress(
            primary.model_path,
            primary.vad_path,
            primary.lang,
            chunks,
            total_samples,
            cancel,
            on_progress,
        );
    }
    if is_canceled(cancel) {
        return Err(DecodeError::Canceled);
    }

    let mut models_cache: Vec<Models> = Vec::new();
    let mut path_index: HashMap<(PathBuf, PathBuf), usize> = HashMap::new();
    let mut candidate_model_idx: Vec<usize> = Vec::with_capacity(unique.len());
    let mut candidate_langs: Vec<String> = Vec::with_capacity(unique.len());
    for spec in &unique {
        if is_canceled(cancel) {
            return Err(DecodeError::Canceled);
        }
        let key = (spec.model_path.to_path_buf(), spec.vad_path.to_path_buf());
        let idx = if let Some(&existing) = path_index.get(&key) {
            existing
        } else {
            let mut loaded =
                Models::load_file(spec.model_path, spec.vad_path).map_err(|e| DecodeError::Engine(e.into()))?;
            loaded.set_threads(4);
            let idx = models_cache.len();
            models_cache.push(loaded);
            path_index.insert(key, idx);
            idx
        };
        candidate_model_idx.push(idx);
        candidate_langs.push(spec.lang.to_owned());
    }
    if is_canceled(cancel) {
        return Err(DecodeError::Canceled);
    }

    let mut lid =
        tinyasr::lid::Model::from_file(lid_path).map_err(|e| DecodeError::Engine(e.into()))?;
    lid.set_threads(4);
    let vad_bytes =
        std::fs::read(primary.vad_path).map_err(|e| DecodeError::Engine(e.to_string()))?;
    let vad = Vad::from_onnx(&vad_bytes).map_err(|e| DecodeError::Engine(e.into()))?;
    let candidate_codes: Vec<&str> = candidate_langs.iter().map(String::as_str).collect();

    let mut segmenter = VadSegmenter::new();
    let mut transcript = String::new();
    let mut sticky_idx = 0usize;
    let mut pushed_samples = 0usize;
    let mut last_progress = 0.0f32;
    let mut report = |samples: usize, finish: bool| {
        let value = if finish {
            1.0
        } else if total_samples > 0 {
            (samples as f32 / total_samples as f32).clamp(last_progress, 0.99)
        } else {
            last_progress
        };
        if value > last_progress {
            last_progress = value;
            on_progress(last_progress);
        }
    };

    let mut handle_segment = |seg: mixed::AudioSegment| -> Result<(), DecodeError> {
        if seg.voiced_samples < MIN_FINAL_VOICED_SAMPLES {
            return Ok(());
        }
        if is_canceled(cancel) {
            return Err(DecodeError::Canceled);
        }
        let scores = mixed::score_candidates(&lid, &seg.voiced_pcm, &candidate_codes);
        let decision = mixed::choose_candidate(&scores, sticky_idx, seg.voiced_samples, false);
        if is_canceled(cancel) {
            return Err(DecodeError::Canceled);
        }
        let model = &models_cache[candidate_model_idx[decision.index]];
        let lang = candidate_codes[decision.index];
        let text = mixed::decode_segment_full(
            model,
            lang,
            &seg.pcm,
            tinyasr::DEFAULT_BEAM,
            || is_canceled(cancel),
        )?;
        if decision.confident {
            sticky_idx = decision.index;
        }
        mixed::join_segments(&mut transcript, &text);
        Ok(())
    };

    for chunk in chunks {
        if is_canceled(cancel) {
            return Err(DecodeError::Canceled);
        }
        check_chunk(&chunk)?;
        pushed_samples = pushed_samples
            .checked_add(chunk.len())
            .ok_or(DecodeError::TooLong)?;
        for event in segmenter.push(&vad, &chunk) {
            if let SegmentEvent::Sealed(seg) = event {
                handle_segment(seg)?;
            }
        }
        report(pushed_samples, false);
    }
    if is_canceled(cancel) {
        return Err(DecodeError::Canceled);
    }
    if let Some(seg) = segmenter.finish() {
        handle_segment(seg)?;
    }
    report(pushed_samples, true);
    Ok(transcript)
}

/// Verified-catalog wrapper for mixed-language file transcription.
/// Falls back cleanly to single-language `decode_file_with_progress` when `extra_models` is empty
/// (or deduplicates down to a single language), so `tiny-lid` is only required when mixing 2+ languages.
#[allow(clippy::too_many_arguments)]
pub fn decode_file_mixed_installed_with_progress<I, F>(
    catalog: &Catalog,
    directory: &Path,
    primary_pack_id: &str,
    primary_lang: &str,
    extra_models: &[LanguageModelSpec],
    chunks: I,
    total_samples: usize,
    cancel: Option<&AtomicBool>,
    on_progress: F,
) -> Result<String, DecodeError>
where
    I: IntoIterator<Item = Vec<f32>>,
    F: FnMut(f32),
{
    let mut resolved: Vec<(PathBuf, PathBuf, String)> = Vec::with_capacity(1 + extra_models.len());
    let (primary_model, primary_vad) = catalog
        .verified_language_paths(primary_pack_id, primary_lang, directory)
        .map_err(DecodeError::Unavailable)?;
    resolved.push((primary_model, primary_vad, primary_lang.to_owned()));
    for extra in extra_models {
        let (model, vad) = catalog
            .verified_language_paths(&extra.pack_id, &extra.lang, directory)
            .map_err(DecodeError::Unavailable)?;
        resolved.push((model, vad, extra.lang.clone()));
    }
    let unique = mixed::dedup_by_lang(resolved, |item| &item.2);
    if unique.len() == 1 {
        let (model, vad, lang) = &unique[0];
        return decode_file_with_progress(
            model,
            vad,
            lang,
            chunks,
            total_samples,
            cancel,
            on_progress,
        );
    }
    let lid_path = catalog
        .verified_asset_path("tiny-lid", directory)
        .map_err(DecodeError::Unavailable)?;
    let refs: Vec<MixedModelRef<'_>> = unique
        .iter()
        .map(|(model, vad, lang)| MixedModelRef {
            model_path: model.as_path(),
            vad_path: vad.as_path(),
            lang: lang.as_str(),
        })
        .collect();
    decode_file_mixed_with_progress(&refs, &lid_path, chunks, total_samples, cancel, on_progress)
}

/// Detect one language among installed candidates before constructing a v10 recognizer session.
/// Low-confidence or silent input returns `None`; the caller must ask for an explicit language.
pub fn detect_installed_language(
    catalog: &Catalog,
    directory: &Path,
    pcm: &[f32],
    min_probability: f32,
) -> Result<Option<(String, f32)>, DecodeError> {
    let candidates = catalog.installed_languages(directory);
    if candidates.is_empty() {
        return Err(DecodeError::Unavailable(
            "no verified installed TinyASR language pack and VAD".into(),
        ));
    }
    let lid = catalog
        .verified_asset_path("tiny-lid", directory)
        .map_err(DecodeError::Unavailable)?;
    let vad = catalog
        .verified_asset_path("silero-vad", directory)
        .map_err(DecodeError::Unavailable)?;
    let codes: Vec<&str> = candidates.iter().map(String::as_str).collect();
    detect_language(&lid, &vad, pcm, &codes, min_probability)
}

/// Low-level TinyLID probe; production callers should use `detect_installed_language`.
pub fn detect_language(
    lid_path: &Path,
    vad_path: &Path,
    pcm: &[f32],
    candidates: &[&str],
    min_probability: f32,
) -> Result<Option<(String, f32)>, DecodeError> {
    if candidates.is_empty()
        || !(0.0..=1.0).contains(&min_probability)
        || pcm.is_empty()
        || pcm.len() > 30 * SAMPLE_RATE
    {
        return Err(DecodeError::InvalidAudio);
    }
    for chunk in pcm.chunks(SAMPLE_RATE) {
        check_chunk(chunk)?;
    }
    let mut lid =
        tinyasr::lid::Model::from_file(lid_path).map_err(|e| DecodeError::Engine(e.into()))?;
    let vad = std::fs::read(vad_path).map_err(|e| DecodeError::Engine(e.to_string()))?;
    lid.set_vad(&vad)
        .map_err(|e| DecodeError::Engine(e.into()))?;
    Ok(lid
        .detect(pcm, candidates)
        .filter(|(_, probability)| *probability >= min_probability))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(text: &str, join: bool) -> Word {
        Word {
            text: text.into(),
            start: 0.0,
            end: 0.1,
            join,
        }
    }

    #[test]
    fn partials_replace_and_final_never_duplicates() {
        let mut state = TranscriptState::default();
        state.apply(Event::Partial {
            open: vec![word("Hello", false)],
            tail: vec![],
        });
        assert_eq!(state.display(), "Hello");
        state.apply(Event::Partial {
            open: vec![word("Hello,", false), word("world", false)],
            tail: vec![],
        });
        assert_eq!(state.display(), "Hello, world");
        state.apply(Event::Commit(vec![
            word("Hello,", false),
            word("world.", false),
        ]));
        state.apply(Event::Partial {
            open: vec![],
            tail: vec![],
        });
        assert_eq!(state.finish(), "Hello, world.");
    }

    #[test]
    fn unicode_join_and_replacement() {
        let mut state = TranscriptState::default();
        state.apply(Event::Commit(vec![word("നമസ്കാരം", false)]));
        state.apply(Event::Partial {
            open: vec![word("ലോകം", false)],
            tail: vec![],
        });
        assert_eq!(state.display(), "നമസ്കാരം ലോകം");
        state.apply(Event::Replace(vec![
            word("നമസ്കാരം,", false),
            word("ലോകം", false),
        ]));
        assert_eq!(state.finish(), "നമസ്കാരം, ലോകം");
        let mut joined = TranscriptState::default();
        joined.apply(Event::Commit(vec![word("你", false), word("好", true)]));
        assert_eq!(joined.finish(), "你好");
    }

    #[test]
    fn invalid_audio_rejected_before_native_push() {
        assert!(matches!(
            check_chunk(&[f32::NAN]),
            Err(DecodeError::InvalidAudio)
        ));
        assert!(matches!(
            check_chunk(&[1.1]),
            Err(DecodeError::InvalidAudio)
        ));
        assert!(matches!(
            check_chunk(&vec![0.0; SAMPLE_RATE + 1]),
            Err(DecodeError::InvalidAudio)
        ));
    }
}
