//! Streaming capture conversion to TinyASR's 16 kHz mono f32 input.
use crate::recognition::SAMPLE_RATE;
use std::error::Error;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioError {
    UnsupportedFormat,
    InvalidFrame,
    ChunkTooLarge,
    TooLong,
}

impl fmt::Display for AudioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedFormat => write!(f, "capture must be 16, 44.1 or 48 kHz mono/stereo"),
            Self::InvalidFrame => write!(f, "invalid or incomplete audio frame"),
            Self::ChunkTooLarge => write!(f, "capture chunk exceeds one second"),
            Self::TooLong => write!(f, "capture exceeds ten minutes"),
        }
    }
}

impl Error for AudioError {}

pub struct AudioNormalizer {
    input_rate: u32,
    channels: usize,
    input_frames: u64,
    output_frames: u64,
    previous: Option<f32>,
}

impl AudioNormalizer {
    pub fn new(input_rate: u32, channels: usize) -> Result<Self, AudioError> {
        if !matches!(input_rate, 16_000 | 44_100 | 48_000) || !matches!(channels, 1 | 2) {
            return Err(AudioError::UnsupportedFormat);
        }
        Ok(Self {
            input_rate,
            channels,
            input_frames: 0,
            output_frames: 0,
            previous: None,
        })
    }

    pub fn push_pcm16(&mut self, samples: &[i16]) -> Result<Vec<f32>, AudioError> {
        self.convert(samples.len(), |index| samples[index] as f32 / 32768.0)
    }

    pub fn push_f32(&mut self, samples: &[f32]) -> Result<Vec<f32>, AudioError> {
        if samples
            .iter()
            .any(|sample| !sample.is_finite() || !(-1.0..=1.0).contains(sample))
        {
            return Err(AudioError::InvalidFrame);
        }
        self.convert(samples.len(), |index| samples[index])
    }

    fn convert(
        &mut self,
        sample_count: usize,
        sample: impl Fn(usize) -> f32,
    ) -> Result<Vec<f32>, AudioError> {
        if !sample_count.is_multiple_of(self.channels) {
            return Err(AudioError::InvalidFrame);
        }
        let frames = sample_count / self.channels;
        if frames > self.input_rate as usize {
            return Err(AudioError::ChunkTooLarge);
        }
        if self.input_frames + frames as u64 > 600 * self.input_rate as u64 {
            return Err(AudioError::TooLong);
        }
        if frames == 0 {
            return Ok(Vec::new());
        }
        let mono: Vec<f32> = (0..frames)
            .map(|frame| {
                let offset = frame * self.channels;
                if self.channels == 1 {
                    sample(offset)
                } else {
                    (sample(offset) + sample(offset + 1)) * 0.5
                }
            })
            .collect();
        let start = self.input_frames;
        let end = start + frames as u64;
        let mut output = Vec::with_capacity(SAMPLE_RATE);
        loop {
            let position = self.output_frames * self.input_rate as u64;
            let left = position / SAMPLE_RATE as u64;
            let fraction = position % SAMPLE_RATE as u64;
            if left >= end || (fraction != 0 && left + 1 >= end) {
                break;
            }
            let at = |index: u64| -> f32 {
                if index < start {
                    self.previous.expect("previous frame is retained")
                } else {
                    mono[(index - start) as usize]
                }
            };
            let first = at(left);
            let value = if fraction == 0 {
                first
            } else {
                let second = at(left + 1);
                first + (second - first) * fraction as f32 / SAMPLE_RATE as f32
            };
            output.push(value);
            self.output_frames += 1;
        }
        self.input_frames = end;
        self.previous = mono.last().copied();
        Ok(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_second_rates_and_channel_formats() {
        for rate in [16_000, 44_100, 48_000] {
            for channels in [1, 2] {
                let mut pcm = AudioNormalizer::new(rate, channels).unwrap();
                let input = vec![8192i16; rate as usize * channels];
                let first = pcm.push_pcm16(&input[..input.len() / 2]).unwrap();
                let second = pcm.push_pcm16(&input[input.len() / 2..]).unwrap();
                let output: Vec<_> = first.into_iter().chain(second).collect();
                assert_eq!(output.len(), SAMPLE_RATE);
                assert!(output.iter().all(|value| (*value - 0.25).abs() < 0.00001));
            }
        }
    }

    #[test]
    fn stereo_downmix_and_chunk_boundaries_are_continuous() {
        let mut normalizer = AudioNormalizer::new(48_000, 2).unwrap();
        let left = normalizer.push_f32(&[1.0, 0.0]).unwrap();
        assert_eq!(left, vec![0.5]);
        let middle = normalizer.push_f32(&[0.0, 0.0, 0.0, 1.0]).unwrap();
        assert!(middle.is_empty());
        let right = normalizer.push_f32(&[1.0, 1.0]).unwrap();
        assert_eq!(right, vec![1.0]);
    }

    #[test]
    fn arbitrary_capture_chunks_match_one_shot_conversion() {
        for rate in [44_100, 48_000] {
            let input: Vec<f32> = (0..rate)
                .map(|index| ((index as f32 / rate as f32) * 12.0).sin() * 0.5)
                .collect();
            let mut full = AudioNormalizer::new(rate, 1).unwrap();
            let expected = full.push_f32(&input).unwrap();
            let mut chunked = AudioNormalizer::new(rate, 1).unwrap();
            let actual: Vec<f32> = input
                .chunks(137)
                .flat_map(|chunk| chunked.push_f32(chunk).unwrap())
                .collect();
            assert_eq!(actual, expected);
            assert_eq!(actual.len(), SAMPLE_RATE);
        }
    }

    #[test]
    fn rejects_bad_frames_before_advancing_state() {
        let mut normalizer = AudioNormalizer::new(44_100, 2).unwrap();
        assert_eq!(normalizer.push_pcm16(&[1]), Err(AudioError::InvalidFrame));
        assert_eq!(
            normalizer.push_f32(&[f32::NAN, 0.0]),
            Err(AudioError::InvalidFrame)
        );
        assert_eq!(
            normalizer.push_f32(&[2.0, 0.0]),
            Err(AudioError::InvalidFrame)
        );
        assert_eq!(normalizer.push_pcm16(&[8192, 8192]).unwrap(), vec![0.25]);
        assert_eq!(
            normalizer.push_pcm16(&vec![0; 44_101 * 2]),
            Err(AudioError::ChunkTooLarge)
        );
        assert!(AudioNormalizer::new(8_000, 1).is_err());
    }
}
