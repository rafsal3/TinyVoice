//! Mixed-language (code-switching) VAD segmentation, TinyLID switching, and full-context decoding.
use crate::recognition::{self, DecodeError, SAMPLE_RATE};
use std::collections::VecDeque;
use tinyasr::{Models, Transcription, Vad, VadState, lid};

/// Silero VAD frame size at 16 kHz (32 ms).
pub const VAD_CHUNK: usize = 512;
const VAD_ON: f32 = 0.50;
const VAD_OFF: f32 = 0.35;

/// Pre-roll kept before speech onset so initial consonants are never clipped (256 ms).
const PRE_ROLL_FRAMES: usize = 8;
/// Trailing silence kept after the last voiced frame of a sealed segment (256 ms).
const TRAIL_KEEP_FRAMES: usize = 8;
/// Silence pause that seals a speech segment for LID + full-context commit (448 ms).
const PAUSE_END_FRAMES: usize = 14;
/// Brief pause accepted once past `SOFT_CAP_SAMPLES` (160 ms).
const SHORT_PAUSE_FRAMES: usize = 5;
/// Soft segment duration cap where the next brief pause seals the segment (10 s).
const SOFT_CAP_SAMPLES: usize = 10 * SAMPLE_RATE;
/// Hard segment duration cap so long monologues still re-evaluate language (14 s).
const HARD_CAP_SAMPLES: usize = 14 * SAMPLE_RATE;

/// Ignore tiny bursts (clicks, taps, breaths) shorter than 160 ms of voiced audio.
pub const MIN_FINAL_VOICED_SAMPLES: usize = 2_560;
/// Short utterances (< 450 ms voiced) stay sticky to the previous language to avoid jitter.
pub const SHORT_STICKY_VOICED_SAMPLES: usize = 7_200;
/// First mid-segment live LID probe after 1.0 s of voiced speech.
pub const LIVE_LID_FIRST_VOICED_SAMPLES: usize = SAMPLE_RATE;
/// Second mid-segment live LID probe after 2.3 s of voiced speech.
pub const LIVE_LID_SECOND_VOICED_SAMPLES: usize = 36_800;
/// Cap audio fed into TinyLID `Mode::Fast` so inference stays <= ~90 ms on desktop.
pub const LID_MAX_SAMPLES: usize = 10 * SAMPLE_RATE;

// Empirically calibrated on real Malayalam + English + Indian-English + noise/silence fixtures:
// - Indian-accented English (`en-sample2`) leans ~59% ML vs ~41% EN -> staying >= 0.65 avoids flips.
// - Real Malayalam (`ml-aana`) hits 88-99.6% ML share (prob 0.27-0.98) from 1-5 s.
// - Clear English (`richard`) hits 78-99.2% EN share (prob 0.065-0.70) from 1-5 s.
// - Noise/silence puts 94-98% mass on `other`, leaving candidate probs <= 0.04.
const LIVE_SWITCH_SHARE: f32 = 0.78;
const LIVE_SWITCH_MIN_PROB: f32 = 0.12;
const FINAL_SWITCH_SHARE: f32 = 0.65;
const FINAL_SWITCH_MIN_PROB: f32 = 0.10;
const FINAL_LONG_VOICED_SAMPLES: usize = 24_000;
const FINAL_LONG_SWITCH_SHARE: f32 = 0.62;
const FINAL_LONG_SWITCH_MIN_PROB: f32 = 0.08;
const STICKY_LOCK_SHARE: f32 = 0.70;
const STICKY_LOCK_MIN_PROB: f32 = 0.12;
const STICKY_LOCK_MIN_VOICED: usize = 9_600;

#[derive(Debug, Clone)]
pub struct AudioSegment {
    pub pcm: Vec<f32>,
    pub voiced_pcm: Vec<f32>,
    pub voiced_samples: usize,
}

#[derive(Debug, Clone)]
pub enum SegmentEvent {
    Onset { pcm: Vec<f32>, voiced_samples: usize },
    Audio { pcm: Vec<f32>, voiced_samples: usize },
    Sealed(AudioSegment),
}

/// Incremental Silero VAD segmenter producing speech segments bounded by natural pauses.
pub struct VadSegmenter {
    vad_state: VadState,
    vad_buf: Vec<f32>,
    in_speech: bool,
    in_segment: bool,
    pre_roll: VecDeque<f32>,
    seg_pcm: Vec<f32>,
    seg_voiced_pcm: Vec<f32>,
    seg_voiced_samples: usize,
    seg_quiet_frames: usize,
    seg_trailing_unvoiced_frames: usize,
    prev_frame_voiced: bool,
}

impl Default for VadSegmenter {
    fn default() -> Self {
        Self::new()
    }
}

impl VadSegmenter {
    pub fn new() -> Self {
        Self {
            vad_state: VadState::new(),
            vad_buf: Vec::with_capacity(VAD_CHUNK * 2),
            in_speech: false,
            in_segment: false,
            pre_roll: VecDeque::with_capacity(PRE_ROLL_FRAMES * VAD_CHUNK),
            seg_pcm: Vec::new(),
            seg_voiced_pcm: Vec::new(),
            seg_voiced_samples: 0,
            seg_quiet_frames: 0,
            seg_trailing_unvoiced_frames: 0,
            prev_frame_voiced: false,
        }
    }

    pub fn in_segment(&self) -> bool {
        self.in_segment
    }

    pub fn current_voiced_pcm(&self) -> &[f32] {
        &self.seg_voiced_pcm
    }

    pub fn push(&mut self, vad: &Vad, chunk: &[f32]) -> Vec<SegmentEvent> {
        let mut events = Vec::new();
        let mut pending_audio: Vec<f32> = Vec::new();
        let mut pending_voiced = 0usize;
        self.vad_buf.extend_from_slice(chunk);

        let full_len = (self.vad_buf.len() / VAD_CHUNK) * VAD_CHUNK;
        let frames: Vec<f32> = self.vad_buf.drain(..full_len).collect();

        for frame in frames.as_chunks::<VAD_CHUNK>().0 {
            let prob = vad.chunk(&mut self.vad_state, frame);
            let voiced = prob > VAD_ON || (self.in_speech && prob > VAD_OFF);
            self.in_speech = voiced;

            if !self.in_segment {
                if voiced {
                    self.in_segment = true;
                    let mut onset = Vec::with_capacity(self.pre_roll.len() + VAD_CHUNK);
                    onset.extend(self.pre_roll.iter().copied());
                    // Keep the final pre-roll frame in voiced_pcm so plosive edges are audible to TinyLID.
                    let edge_start = self.pre_roll.len().saturating_sub(VAD_CHUNK);
                    self.seg_voiced_pcm.clear();
                    for sample in self.pre_roll.iter().skip(edge_start) {
                        if self.seg_voiced_pcm.len() < LID_MAX_SAMPLES {
                            self.seg_voiced_pcm.push(*sample);
                        }
                    }
                    self.pre_roll.clear();
                    onset.extend_from_slice(frame);
                    self.seg_pcm.clear();
                    self.seg_pcm.extend_from_slice(&onset);
                    self.append_voiced(frame);
                    self.seg_voiced_samples = VAD_CHUNK;
                    self.seg_quiet_frames = 0;
                    self.seg_trailing_unvoiced_frames = 0;
                    self.prev_frame_voiced = true;
                    events.push(SegmentEvent::Onset {
                        pcm: onset,
                        voiced_samples: VAD_CHUNK,
                    });
                } else {
                    self.push_pre_roll(frame);
                    self.prev_frame_voiced = false;
                }
                continue;
            }

            self.seg_pcm.extend_from_slice(frame);
            pending_audio.extend_from_slice(frame);
            if voiced {
                self.append_voiced(frame);
                self.seg_voiced_samples += VAD_CHUNK;
                pending_voiced += VAD_CHUNK;
                self.seg_quiet_frames = 0;
                self.seg_trailing_unvoiced_frames = 0;
                self.prev_frame_voiced = true;
            } else {
                if self.prev_frame_voiced {
                    // Keep 1 trailing frame after voiced speech so word endings survive into TinyLID.
                    self.append_voiced(frame);
                }
                self.seg_quiet_frames += 1;
                self.seg_trailing_unvoiced_frames += 1;
                self.prev_frame_voiced = false;
            }

            let seal_pause = self.seg_quiet_frames >= PAUSE_END_FRAMES;
            let seal_soft_cap = self.seg_pcm.len() >= SOFT_CAP_SAMPLES
                && self.seg_quiet_frames >= SHORT_PAUSE_FRAMES;
            let seal_hard_cap = self.seg_pcm.len() >= HARD_CAP_SAMPLES;
            if seal_pause || seal_soft_cap || seal_hard_cap {
                if !pending_audio.is_empty() {
                    events.push(SegmentEvent::Audio {
                        pcm: std::mem::take(&mut pending_audio),
                        voiced_samples: pending_voiced,
                    });
                    pending_voiced = 0;
                }
                events.push(SegmentEvent::Sealed(self.seal_current(true)));
            }
        }

        if !pending_audio.is_empty() {
            events.push(SegmentEvent::Audio {
                pcm: pending_audio,
                voiced_samples: pending_voiced,
            });
        }
        events
    }

    pub fn finish(&mut self) -> Option<AudioSegment> {
        if !self.in_segment {
            self.vad_buf.clear();
            self.pre_roll.clear();
            return None;
        }
        if !self.vad_buf.is_empty() {
            let rest = std::mem::take(&mut self.vad_buf);
            self.seg_pcm.extend_from_slice(&rest);
        }
        Some(self.seal_current(false))
    }

    fn append_voiced(&mut self, frame: &[f32]) {
        let remaining = LID_MAX_SAMPLES.saturating_sub(self.seg_voiced_pcm.len());
        if remaining > 0 {
            let take = remaining.min(frame.len());
            self.seg_voiced_pcm.extend_from_slice(&frame[..take]);
        }
    }

    fn push_pre_roll(&mut self, frame: &[f32]) {
        let max_len = PRE_ROLL_FRAMES * VAD_CHUNK;
        for &sample in frame {
            if self.pre_roll.len() == max_len {
                self.pre_roll.pop_front();
            }
            self.pre_roll.push_back(sample);
        }
    }

    fn seal_current(&mut self, refill_pre_roll: bool) -> AudioSegment {
        let mut pcm = std::mem::take(&mut self.seg_pcm);
        let voiced_pcm = std::mem::take(&mut self.seg_voiced_pcm);
        let voiced_samples = self.seg_voiced_samples;
        let extra_unvoiced = self
            .seg_trailing_unvoiced_frames
            .saturating_sub(TRAIL_KEEP_FRAMES);
        if extra_unvoiced > 0 {
            let trim_samples = (extra_unvoiced * VAD_CHUNK).min(pcm.len());
            let keep_len = pcm.len() - trim_samples;
            if refill_pre_roll {
                self.pre_roll.clear();
                for frame in pcm[keep_len..].chunks(VAD_CHUNK) {
                    self.push_pre_roll(frame);
                }
            }
            pcm.truncate(keep_len);
        } else {
            self.pre_roll.clear();
        }
        self.in_segment = false;
        self.seg_voiced_samples = 0;
        self.seg_quiet_frames = 0;
        self.seg_trailing_unvoiced_frames = 0;
        self.prev_frame_voiced = false;
        AudioSegment {
            pcm,
            voiced_pcm,
            voiced_samples,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LidDecision {
    pub index: usize,
    pub share: f32,
    pub prob: f32,
    pub switched: bool,
    pub confident: bool,
}

/// Pure candidate selection with hysteresis so short fillers or ambiguous accents never jitter.
pub fn choose_candidate(
    probs_for_candidates: &[f32],
    current_index: usize,
    voiced_samples: usize,
    is_live: bool,
) -> LidDecision {
    if probs_for_candidates.is_empty() {
        return LidDecision {
            index: 0,
            share: 0.0,
            prob: 0.0,
            switched: false,
            confident: false,
        };
    }
    let current = current_index.min(probs_for_candidates.len() - 1);
    let mut best_idx = current;
    let mut best_prob = f32::NEG_INFINITY;
    let mut sum = 0.0f32;
    for (idx, &raw_p) in probs_for_candidates.iter().enumerate() {
        let p = if raw_p.is_finite() && raw_p > 0.0 {
            raw_p
        } else {
            0.0
        };
        sum += p;
        if p > best_prob {
            best_prob = p;
            best_idx = idx;
        }
    }
    if sum <= 0.0 || !best_prob.is_finite() || best_prob <= 0.0 {
        return LidDecision {
            index: current,
            share: 0.0,
            prob: 0.0,
            switched: false,
            confident: false,
        };
    }
    let share = best_prob / sum;
    let current_prob = probs_for_candidates[current].max(0.0);
    let current_share = current_prob / sum;

    if best_idx == current {
        let confident = voiced_samples >= STICKY_LOCK_MIN_VOICED
            && share >= STICKY_LOCK_SHARE
            && best_prob >= STICKY_LOCK_MIN_PROB;
        return LidDecision {
            index: current,
            share,
            prob: best_prob,
            switched: false,
            confident,
        };
    }

    if voiced_samples < SHORT_STICKY_VOICED_SAMPLES {
        return LidDecision {
            index: current,
            share: current_share,
            prob: current_prob,
            switched: false,
            confident: false,
        };
    }

    let (min_share, min_prob) = if is_live {
        (LIVE_SWITCH_SHARE, LIVE_SWITCH_MIN_PROB)
    } else if voiced_samples >= FINAL_LONG_VOICED_SAMPLES {
        (FINAL_LONG_SWITCH_SHARE, FINAL_LONG_SWITCH_MIN_PROB)
    } else {
        (FINAL_SWITCH_SHARE, FINAL_SWITCH_MIN_PROB)
    };

    if share >= min_share && best_prob >= min_prob {
        let confident = voiced_samples >= STICKY_LOCK_MIN_VOICED
            && share >= STICKY_LOCK_SHARE
            && best_prob >= STICKY_LOCK_MIN_PROB;
        LidDecision {
            index: best_idx,
            share,
            prob: best_prob,
            switched: true,
            confident,
        }
    } else {
        LidDecision {
            index: current,
            share: current_share,
            prob: current_prob,
            switched: false,
            confident: false,
        }
    }
}

fn base_subtag(code: &str) -> &str {
    code.split(['-', '_']).next().unwrap_or(code)
}

fn matches_candidate_exact_or_base(candidate: &str, lid_lang: &str) -> (bool, bool) {
    if candidate.eq_ignore_ascii_case(lid_lang) {
        return (true, true);
    }
    let cand_base = base_subtag(candidate);
    let lang_base = base_subtag(lid_lang);
    let base_match = cand_base.eq_ignore_ascii_case(lid_lang)
        || (cand_base.len() == candidate.len() && candidate.eq_ignore_ascii_case(lang_base));
    (false, base_match)
}

/// Runs TinyLID `Mode::Fast` restricted strictly to `candidates` and returns one mass per candidate.
pub fn score_candidates(
    lid_model: &lid::Model,
    voiced_pcm: &[f32],
    candidates: &[&str],
) -> Vec<f32> {
    if candidates.is_empty() || voiced_pcm.is_empty() {
        return vec![0.0; candidates.len()];
    }
    let slice = if voiced_pcm.len() > LID_MAX_SAMPLES {
        &voiced_pcm[..LID_MAX_SAMPLES]
    } else {
        voiced_pcm
    };
    let raw = lid_model.predict_parallel(slice, lid::Mode::Fast);
    let restricted = lid_model.restrict(&raw, candidates);
    let mut scores = vec![0.0f32; candidates.len()];
    let langs = lid_model.languages();
    for (idx, lid_lang) in langs.iter().enumerate() {
        let Some(&p) = restricted.get(idx) else {
            break;
        };
        if p <= 0.0 || !p.is_finite() {
            continue;
        }
        if let Some(exact) = candidates
            .iter()
            .position(|cand| matches_candidate_exact_or_base(cand, lid_lang).0)
        {
            scores[exact] += p;
        } else if let Some(base) = candidates
            .iter()
            .position(|cand| matches_candidate_exact_or_base(cand, lid_lang).1)
        {
            scores[base] += p;
        }
    }
    scores
}

/// Deduplicates entries by case-insensitive language code while preserving order (primary first).
pub fn dedup_by_lang<T>(items: Vec<T>, lang_of: impl Fn(&T) -> &str) -> Vec<T> {
    let mut out: Vec<T> = Vec::with_capacity(items.len());
    for item in items {
        let lang = lang_of(&item).trim();
        if out.iter().any(|existing| lang_of(existing).trim().eq_ignore_ascii_case(lang)) {
            continue;
        }
        out.push(item);
    }
    out
}

/// Joins finalized mixed-language segment text with a single ASCII space.
pub fn join_segments(committed: &mut String, segment_text: &str) {
    let trimmed = segment_text.trim();
    if trimmed.is_empty() {
        return;
    }
    if !committed.is_empty() {
        committed.push(' ');
    }
    committed.push_str(trimmed);
}

/// Full-context decode of a single finalized speech segment with zero context bleed across languages.
pub fn decode_segment_full(
    models: &Models,
    lang: &str,
    pcm: &[f32],
    beam: usize,
    is_canceled: impl Fn() -> bool,
) -> Result<String, DecodeError> {
    if pcm.is_empty() {
        return Ok(String::new());
    }
    if is_canceled() {
        return Err(DecodeError::Canceled);
    }
    let mut tx = Transcription::new(models, lang, beam).map_err(DecodeError::Engine)?;
    tx.push(pcm);
    tx.finish();
    let mut out = String::new();
    for words in tx {
        if is_canceled() {
            return Err(DecodeError::Canceled);
        }
        recognition::append_words(&mut out, &words, false);
    }
    Ok(out.trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choose_candidate_applies_short_filler_and_ambiguity_hysteresis() {
        // Short filler (< 450 ms) stays sticky even with strong probability.
        let d = choose_candidate(&[0.05, 0.90], 0, 5_000, false);
        assert_eq!(d.index, 0);
        assert!(!d.switched);
        assert!(!d.confident);

        // Ambiguous Indian-English-like 59/41 split stays sticky on primary.
        let d = choose_candidate(&[0.145, 0.210], 0, 80_000, false);
        assert_eq!(d.index, 0);
        assert!(!d.switched);

        // Noise / silence where `other` dominates (both candidate probs tiny) stays sticky.
        let d = choose_candidate(&[0.015, 0.032], 0, 48_000, false);
        assert_eq!(d.index, 0);
        assert!(!d.switched);

        // Clear Malayalam vs English segment switches cleanly and locks sticky.
        let d = choose_candidate(&[0.021, 0.288], 0, 16_000, false);
        assert_eq!(d.index, 1);
        assert!(d.switched);
        assert!(d.confident);

        // Live switching is stricter than final switching to avoid preview flicker.
        let d_live = choose_candidate(&[0.10, 0.25], 0, 20_000, true);
        assert_eq!(d_live.index, 0);
        assert!(!d_live.switched);
        let d_final = choose_candidate(&[0.10, 0.25], 0, 20_000, false);
        assert_eq!(d_final.index, 1);
        assert!(d_final.switched);

        // Non-finite inputs never panic or switch.
        let d_nan = choose_candidate(&[f32::NAN, f32::INFINITY], 0, 48_000, false);
        assert_eq!(d_nan.index, 0);
        assert!(!d_nan.switched);
    }

    #[test]
    fn dedup_and_join_preserve_primary_and_spacing() {
        let items = vec![
            ("ta-te-kn-ml", "ml"),
            ("ta-te-kn-ml", "ML"),
            ("en-ru-uk", "en"),
            ("en-ru-uk", "En"),
        ];
        let deduped = dedup_by_lang(items, |x| x.1);
        assert_eq!(deduped, vec![("ta-te-kn-ml", "ml"), ("en-ru-uk", "en")]);

        let mut text = String::new();
        join_segments(&mut text, "   ");
        assert_eq!(text, "");
        join_segments(&mut text, "  നമസ്കാരം, ");
        join_segments(&mut text, " let's test this right now. ");
        join_segments(&mut text, "വളരെ നല്ലത്.");
        assert_eq!(text, "നമസ്കാരം, let's test this right now. വളരെ നല്ലത്.");
    }

    #[test]
    fn candidate_matching_prefers_exact_over_base_subtag() {
        assert_eq!(matches_candidate_exact_or_base("ml", "ml"), (true, true));
        assert_eq!(matches_candidate_exact_or_base("ML", "ml"), (true, true));
        assert_eq!(
            matches_candidate_exact_or_base("ku-Sorani", "ku-Sorani"),
            (true, true)
        );
        assert_eq!(
            matches_candidate_exact_or_base("ku-Sorani", "ku-Kurmanji"),
            (false, false)
        );
        assert_eq!(
            matches_candidate_exact_or_base("uz-Cyrl", "uz"),
            (false, true)
        );
    }
}
