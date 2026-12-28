//! Single-language TinyASR v10 decoding and transcript reconciliation.
use crate::catalog::Catalog;
use serde::{Deserialize, Serialize};
use std::error::Error;
use std::fmt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use tinyasr::{Event, Models, Options, Session, Transcription, Word};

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

fn append_words(out: &mut String, words: &[Word], has_prefix: bool) {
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
