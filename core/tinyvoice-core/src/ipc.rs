//! Bounded length-prefixed IPC framing for the isolated desktop TinyASR worker.
use crate::recognition::{self, UpdateKind};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::io::{self, Read, Write};
use std::path::PathBuf;

pub const PROTOCOL_VERSION: u32 = 1;
pub const MAX_CONTROL_FRAME_BYTES: usize = 256 * 1024;
const AUDIO_HEADER_BYTES: usize = 16;
pub const MAX_AUDIO_FRAME_BYTES: usize = AUDIO_HEADER_BYTES + recognition::SAMPLE_RATE * 4;
const TAG_CONTROL: u8 = 0x01;
const TAG_AUDIO: u8 = 0x02;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LanguageModelSpec {
    pub pack_id: String,
    pub lang: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WorkerRequest {
    Configure {
        threads: usize,
    },
    Ping {
        id: u64,
    },
    Start {
        generation: u64,
        models_dir: PathBuf,
        pack_id: String,
        lang: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        extra_models: Vec<LanguageModelSpec>,
    },
    Stop {
        generation: u64,
        last_sequence: u64,
    },
    Cancel {
        generation: u64,
    },
    Unload,
    Shutdown,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WorkerResponse {
    Ready {
        protocol_version: u32,
        api_version: u32,
    },
    Pong {
        id: u64,
        loaded: bool,
        active_generation: Option<u64>,
    },
    Loading {
        generation: u64,
    },
    Listening {
        generation: u64,
    },
    Text {
        generation: u64,
        kind: UpdateKind,
        committed: String,
        tentative: String,
    },
    Final {
        generation: u64,
        text: String,
    },
    Canceled {
        generation: u64,
    },
    Error {
        generation: u64,
        message: String,
    },
    Unloaded,
}

#[derive(Debug)]
pub enum Frame {
    Control(Vec<u8>),
    Audio {
        generation: u64,
        sequence: u64,
        pcm: Vec<f32>,
    },
}

#[derive(Debug)]
pub enum FrameError {
    Io(io::Error),
    UnknownTag(u8),
    TooLarge,
    InvalidAudio,
    Codec(String),
}

impl fmt::Display for FrameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "worker IPC I/O: {e}"),
            Self::UnknownTag(tag) => write!(f, "unknown worker IPC tag: {tag}"),
            Self::TooLarge => write!(f, "worker IPC frame exceeds limit"),
            Self::InvalidAudio => write!(f, "invalid audio frame in worker IPC"),
            Self::Codec(e) => write!(f, "worker IPC codec: {e}"),
        }
    }
}

impl std::error::Error for FrameError {}

impl From<io::Error> for FrameError {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}

pub fn write_control<T: Serialize>(writer: &mut impl Write, message: &T) -> Result<(), FrameError> {
    let payload = serde_json::to_vec(message).map_err(|e| FrameError::Codec(e.to_string()))?;
    if payload.len() > MAX_CONTROL_FRAME_BYTES {
        return Err(FrameError::TooLarge);
    }
    let len = payload.len() as u32;
    writer.write_all(&[TAG_CONTROL])?;
    writer.write_all(&len.to_le_bytes())?;
    writer.write_all(&payload)?;
    writer.flush()?;
    Ok(())
}

pub fn write_audio(
    writer: &mut impl Write,
    generation: u64,
    sequence: u64,
    pcm: &[f32],
) -> Result<(), FrameError> {
    recognition::check_chunk(pcm).map_err(|_| FrameError::InvalidAudio)?;
    let byte_len = AUDIO_HEADER_BYTES + pcm.len() * 4;
    if byte_len > MAX_AUDIO_FRAME_BYTES {
        return Err(FrameError::TooLarge);
    }
    let mut header = [0u8; 1 + 4 + AUDIO_HEADER_BYTES];
    header[0] = TAG_AUDIO;
    header[1..5].copy_from_slice(&(byte_len as u32).to_le_bytes());
    header[5..13].copy_from_slice(&generation.to_le_bytes());
    header[13..21].copy_from_slice(&sequence.to_le_bytes());
    writer.write_all(&header)?;
    let mut bytes = Vec::with_capacity(pcm.len() * 4);
    for sample in pcm {
        bytes.extend_from_slice(&sample.to_le_bytes());
    }
    writer.write_all(&bytes)?;
    writer.flush()?;
    Ok(())
}

/// Reads one bounded frame. Clean EOF before the tag byte returns `Ok(None)`.
pub fn read_frame(reader: &mut impl Read) -> Result<Option<Frame>, FrameError> {
    let mut tag = [0u8; 1];
    match reader.read(&mut tag) {
        Ok(0) => return Ok(None),
        Ok(1) => {}
        Ok(_) => unreachable!(),
        Err(error) if error.kind() == io::ErrorKind::Interrupted => return read_frame(reader),
        Err(error) => return Err(FrameError::Io(error)),
    }
    let mut len_buf = [0u8; 4];
    reader.read_exact(&mut len_buf)?;
    let len = u32::from_le_bytes(len_buf) as usize;
    match tag[0] {
        TAG_CONTROL => {
            if len == 0 || len > MAX_CONTROL_FRAME_BYTES {
                return Err(FrameError::TooLarge);
            }
            let mut buf = vec![0u8; len];
            reader.read_exact(&mut buf)?;
            Ok(Some(Frame::Control(buf)))
        }
        TAG_AUDIO => {
            if !(AUDIO_HEADER_BYTES..=MAX_AUDIO_FRAME_BYTES).contains(&len) {
                return Err(FrameError::TooLarge);
            }
            let sample_bytes = len - AUDIO_HEADER_BYTES;
            if !sample_bytes.is_multiple_of(4) {
                return Err(FrameError::InvalidAudio);
            }
            let mut header = [0u8; AUDIO_HEADER_BYTES];
            reader.read_exact(&mut header)?;
            let generation = u64::from_le_bytes(header[0..8].try_into().expect("8 bytes"));
            let sequence = u64::from_le_bytes(header[8..16].try_into().expect("8 bytes"));
            let mut buf = vec![0u8; sample_bytes];
            reader.read_exact(&mut buf)?;
            let pcm: Vec<f32> = buf
                .as_chunks::<4>()
                .0
                .iter()
                .map(|chunk| f32::from_le_bytes(*chunk))
                .collect();
            recognition::check_chunk(&pcm).map_err(|_| FrameError::InvalidAudio)?;
            Ok(Some(Frame::Audio {
                generation,
                sequence,
                pcm,
            }))
        }
        other => Err(FrameError::UnknownTag(other)),
    }
}

pub fn decode_control<T: for<'de> Deserialize<'de>>(bytes: &[u8]) -> Result<T, FrameError> {
    serde_json::from_slice(bytes).map_err(|e| FrameError::Codec(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn round_trips_control_and_binary_audio_and_rejects_oversized() {
        let mut buf = Vec::new();
        write_control(
            &mut buf,
            &WorkerRequest::Start {
                generation: 7,
                models_dir: PathBuf::from("/models"),
                pack_id: "en-ru-uk".into(),
                lang: "en".into(),
                extra_models: Vec::new(),
            },
        )
        .unwrap();
        write_audio(&mut buf, 7, 1, &[0.0, -0.5, 0.25, 1.0]).unwrap();
        let mut cursor = Cursor::new(buf);
        let Frame::Control(bytes) = read_frame(&mut cursor).unwrap().unwrap() else {
            panic!("expected control frame");
        };
        let json_str = std::str::from_utf8(&bytes).unwrap();
        assert!(!json_str.contains("extra_models"));
        let req: WorkerRequest = decode_control(&bytes).unwrap();
        assert!(matches!(
            req,
            WorkerRequest::Start {
                generation: 7,
                ref extra_models,
                ..
            } if extra_models.is_empty()
        ));
        let legacy = br#"{"type":"start","generation":3,"models_dir":"/m","pack_id":"ta-te-kn-ml","lang":"ml"}"#;
        let legacy_req: WorkerRequest = decode_control(legacy).unwrap();
        assert!(matches!(
            legacy_req,
            WorkerRequest::Start {
                generation: 3,
                ref extra_models,
                ..
            } if extra_models.is_empty()
        ));
        let mut mixed_buf = Vec::new();
        write_control(
            &mut mixed_buf,
            &WorkerRequest::Start {
                generation: 9,
                models_dir: PathBuf::from("/models"),
                pack_id: "ta-te-kn-ml".into(),
                lang: "ml".into(),
                extra_models: vec![LanguageModelSpec {
                    pack_id: "en-ru-uk".into(),
                    lang: "en".into(),
                }],
            },
        )
        .unwrap();
        let Frame::Control(mixed_bytes) = read_frame(&mut Cursor::new(mixed_buf)).unwrap().unwrap()
        else {
            panic!("expected control frame");
        };
        let mixed_req: WorkerRequest = decode_control(&mixed_bytes).unwrap();
        assert!(matches!(
            mixed_req,
            WorkerRequest::Start {
                generation: 9,
                ref extra_models,
                ..
            } if extra_models.len() == 1
                && extra_models[0].pack_id == "en-ru-uk"
                && extra_models[0].lang == "en"
        ));
        let Frame::Audio {
            generation,
            sequence,
            pcm,
        } = read_frame(&mut cursor).unwrap().unwrap()
        else {
            panic!("expected audio frame");
        };
        assert_eq!(generation, 7);
        assert_eq!(sequence, 1);
        assert_eq!(pcm, vec![0.0, -0.5, 0.25, 1.0]);
        assert!(read_frame(&mut cursor).unwrap().is_none());

        let mut bad = vec![TAG_CONTROL];
        bad.extend_from_slice(&((MAX_CONTROL_FRAME_BYTES as u32) + 1).to_le_bytes());
        assert!(matches!(
            read_frame(&mut Cursor::new(bad)),
            Err(FrameError::TooLarge)
        ));

        let mut bad_tag = vec![0x7f, 0, 0, 0, 0];
        assert!(matches!(
            read_frame(&mut Cursor::new(&mut bad_tag)),
            Err(FrameError::UnknownTag(0x7f))
        ));
    }

    #[test]
    fn rejects_non_finite_or_out_of_range_audio_on_decode() {
        let mut buf = vec![TAG_AUDIO];
        let byte_len = (AUDIO_HEADER_BYTES + 4) as u32;
        buf.extend_from_slice(&byte_len.to_le_bytes());
        buf.extend_from_slice(&1u64.to_le_bytes());
        buf.extend_from_slice(&1u64.to_le_bytes());
        buf.extend_from_slice(&f32::NAN.to_le_bytes());
        assert!(matches!(
            read_frame(&mut Cursor::new(buf)),
            Err(FrameError::InvalidAudio)
        ));
    }
}
