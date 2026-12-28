//! Panic-safe C ABI wrapper around `tinyvoice-core` for the Android JNI shim.
//! Every `extern "C"` entry point catches panics so unwinding never crosses into Java.
#![allow(clippy::not_unsafe_ptr_arg_deref)]
use serde_json::json;
use std::ffi::{CStr, c_char};
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::slice;
use std::sync::Mutex;
use std::time::Duration;
use tinyvoice_core::{
    audio::AudioNormalizer,
    catalog::Catalog,
    pack, recognition,
    worker::{CoreWorker, WorkerConfig, WorkerEvent},
};

struct FeedNormalizer {
    generation: u64,
    rate: u32,
    channels: usize,
    normalizer: AudioNormalizer,
    pending: Vec<f32>,
}

pub struct TvWorker {
    inner: CoreWorker,
    normalizer: Mutex<Option<FeedNormalizer>>,
}

fn cstr_to_str<'a>(ptr: *const c_char, name: &str) -> Result<&'a str, String> {
    if ptr.is_null() {
        return Err(format!("null {name}"));
    }
    // SAFETY: Caller passes a valid NUL-terminated UTF-8 string for the duration of the call.
    unsafe { CStr::from_ptr(ptr) }
        .to_str()
        .map_err(|_| format!("invalid UTF-8 in {name}"))
}

fn write_c_string(buf: *mut c_char, len: usize, text: &str) -> i32 {
    if buf.is_null() || len == 0 {
        return -2;
    }
    let bytes = text.as_bytes();
    if bytes.len() + 1 > len {
        return -2;
    }
    // SAFETY: Caller guarantees `buf` is writable for `len` bytes.
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), buf.cast::<u8>(), bytes.len());
        *buf.add(bytes.len()) = 0;
    }
    1
}

fn write_err(err_buf: *mut c_char, err_len: usize, message: &str) {
    if err_buf.is_null() || err_len == 0 {
        return;
    }
    let max_copy = err_len.saturating_sub(1);
    let mut end = message.len().min(max_copy);
    while end > 0 && !message.is_char_boundary(end) {
        end -= 1;
    }
    let bytes = &message.as_bytes()[..end];
    // SAFETY: Caller guarantees `err_buf` is writable for `err_len` bytes.
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), err_buf.cast::<u8>(), bytes.len());
        *err_buf.add(bytes.len()) = 0;
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn tv_api_version() -> u32 {
    catch_unwind(tinyasr::version).unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn tv_worker_new(
    idle_timeout_secs: i64,
    threads: u32,
    low_cpu: i32,
    pin_big_cores: i32,
) -> *mut TvWorker {
    catch_unwind(|| {
        let idle_timeout = if idle_timeout_secs < 0 {
            None
        } else {
            Some(Duration::from_secs(idle_timeout_secs as u64))
        };
        let config = WorkerConfig {
            idle_timeout,
            threads: threads.max(1) as usize,
            low_cpu: low_cpu != 0,
            pin_big_cores: pin_big_cores != 0,
        };
        let Ok(inner) = CoreWorker::new(config) else {
            return std::ptr::null_mut();
        };
        Box::into_raw(Box::new(TvWorker {
            inner,
            normalizer: Mutex::new(None),
        }))
    })
    .unwrap_or(std::ptr::null_mut())
}

#[unsafe(no_mangle)]
pub extern "C" fn tv_worker_free(worker: *mut TvWorker) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if !worker.is_null() {
            // SAFETY: `worker` was returned by `tv_worker_new` and is freed exactly once.
            unsafe {
                drop(Box::from_raw(worker));
            }
        }
    }));
}

#[unsafe(no_mangle)]
pub extern "C" fn tv_worker_start_installed(
    worker: *mut TvWorker,
    models_dir: *const c_char,
    pack_id: *const c_char,
    lang: *const c_char,
    out_generation: *mut u64,
    err_buf: *mut c_char,
    err_len: usize,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if worker.is_null() || out_generation.is_null() {
            write_err(err_buf, err_len, "null worker or output pointer");
            return -1;
        }
        let result = (|| -> Result<u64, String> {
            let models_dir = cstr_to_str(models_dir, "models_dir")?;
            let pack_id = cstr_to_str(pack_id, "pack_id")?;
            let lang = cstr_to_str(lang, "lang")?;
            let catalog = Catalog::official()?;
            // SAFETY: Pointer checked non-null and owned by caller for the call duration.
            let tv = unsafe { &*worker };
            let generation = tv
                .inner
                .start_installed(&catalog, Path::new(models_dir), pack_id, lang)
                .map_err(|e| format!("{e:?}"))?;
            if let Ok(mut slot) = tv.normalizer.lock() {
                *slot = None;
            }
            Ok(generation)
        })();
        match result {
            Ok(generation) => {
                // SAFETY: Checked non-null above.
                unsafe {
                    *out_generation = generation;
                }
                0
            }
            Err(message) => {
                write_err(err_buf, err_len, &message);
                -1
            }
        }
    }))
    .unwrap_or_else(|_| {
        write_err(err_buf, err_len, "panic in tv_worker_start_installed");
        -1
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn tv_worker_feed_pcm16(
    worker: *mut TvWorker,
    generation: u64,
    samples: *const i16,
    sample_count: usize,
    sample_rate: u32,
    channels: u32,
    err_buf: *mut c_char,
    err_len: usize,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if worker.is_null() || (sample_count > 0 && samples.is_null()) {
            write_err(err_buf, err_len, "null worker or audio buffer");
            return -1;
        }
        let result = (|| -> Result<(), String> {
            // SAFETY: Checked non-null when `sample_count > 0`.
            let pcm = if sample_count == 0 {
                &[]
            } else {
                unsafe { slice::from_raw_parts(samples, sample_count) }
            };
            // SAFETY: Checked non-null above.
            let tv = unsafe { &*worker };
            let mut slot = tv
                .normalizer
                .lock()
                .map_err(|_| "normalizer lock poisoned".to_owned())?;
            let ch = channels as usize;
            let needs_reset = slot
                .as_ref()
                .is_none_or(|n| n.generation != generation || n.rate != sample_rate || n.channels != ch);
            if needs_reset {
                *slot = Some(FeedNormalizer {
                    generation,
                    rate: sample_rate,
                    channels: ch,
                    normalizer: AudioNormalizer::new(sample_rate, ch).map_err(|e| e.to_string())?,
                    pending: Vec::with_capacity(recognition::SAMPLE_RATE / 5),
                });
            }
            let state = slot.as_mut().expect("initialized above");
            let max_step = (sample_rate as usize).saturating_mul(ch).max(ch);
            for chunk in pcm.chunks(max_step) {
                let converted = state
                    .normalizer
                    .push_pcm16(chunk)
                    .map_err(|e| e.to_string())?;
                state.pending.extend_from_slice(&converted);
                while state.pending.len() >= 1_600 {
                    let frame: Vec<f32> = state.pending.drain(..1_600).collect();
                    tv.inner
                        .feed(generation, frame)
                        .map_err(|e| format!("{e:?}"))?;
                }
            }
            Ok(())
        })();
        match result {
            Ok(()) => 0,
            Err(message) => {
                write_err(err_buf, err_len, &message);
                -1
            }
        }
    }))
    .unwrap_or_else(|_| {
        write_err(err_buf, err_len, "panic in tv_worker_feed_pcm16");
        -1
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn tv_worker_stop(
    worker: *mut TvWorker,
    generation: u64,
    err_buf: *mut c_char,
    err_len: usize,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if worker.is_null() {
            write_err(err_buf, err_len, "null worker");
            return -1;
        }
        let result = (|| -> Result<(), String> {
            // SAFETY: Checked non-null above.
            let tv = unsafe { &*worker };
            if let Ok(mut slot) = tv.normalizer.lock()
                && let Some(state) = slot.take()
                && state.generation == generation
                && !state.pending.is_empty()
            {
                for chunk in state.pending.chunks(recognition::SAMPLE_RATE) {
                    tv.inner
                        .feed(generation, chunk.to_vec())
                        .map_err(|e| format!("{e:?}"))?;
                }
            }
            tv.inner.stop(generation).map_err(|e| format!("{e:?}"))
        })();
        match result {
            Ok(()) => 0,
            Err(message) => {
                write_err(err_buf, err_len, &message);
                -1
            }
        }
    }))
    .unwrap_or_else(|_| {
        write_err(err_buf, err_len, "panic in tv_worker_stop");
        -1
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn tv_worker_cancel(
    worker: *mut TvWorker,
    generation: u64,
    err_buf: *mut c_char,
    err_len: usize,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if worker.is_null() {
            write_err(err_buf, err_len, "null worker");
            return -1;
        }
        // SAFETY: Checked non-null above.
        let tv = unsafe { &*worker };
        if let Ok(mut slot) = tv.normalizer.lock()
            && slot.as_ref().is_some_and(|s| s.generation == generation)
        {
            *slot = None;
        }
        match tv.inner.cancel(generation) {
            Ok(()) => 0,
            Err(e) => {
                write_err(err_buf, err_len, &format!("{e:?}"));
                -1
            }
        }
    }))
    .unwrap_or_else(|_| {
        write_err(err_buf, err_len, "panic in tv_worker_cancel");
        -1
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn tv_worker_unload_if_idle(
    worker: *mut TvWorker,
    err_buf: *mut c_char,
    err_len: usize,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if worker.is_null() {
            write_err(err_buf, err_len, "null worker");
            return -1;
        }
        // SAFETY: Checked non-null above.
        let tv = unsafe { &*worker };
        match tv.inner.unload_if_idle() {
            Ok(()) => 0,
            Err(e) => {
                write_err(err_buf, err_len, &format!("{e:?}"));
                -1
            }
        }
    }))
    .unwrap_or_else(|_| {
        write_err(err_buf, err_len, "panic in tv_worker_unload_if_idle");
        -1
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn tv_worker_poll_event_json(
    worker: *mut TvWorker,
    out_buf: *mut c_char,
    out_len: usize,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if worker.is_null() {
            return -1;
        }
        // SAFETY: Checked non-null above.
        let tv = unsafe { &*worker };
        let Some(event) = tv.inner.try_event() else {
            return 0;
        };
        let payload = match event {
            WorkerEvent::Loading { generation } => {
                json!({ "type": "loading", "generation": generation })
            }
            WorkerEvent::Listening { generation } => {
                json!({ "type": "listening", "generation": generation })
            }
            WorkerEvent::Text {
                generation,
                kind,
                committed,
                tentative,
            } => json!({
                "type": "text",
                "generation": generation,
                "kind": kind,
                "committed": committed,
                "tentative": tentative,
            }),
            WorkerEvent::Final { generation, text } => {
                json!({ "type": "final", "generation": generation, "text": text })
            }
            WorkerEvent::Canceled { generation } => {
                json!({ "type": "canceled", "generation": generation })
            }
            WorkerEvent::Error {
                generation,
                message,
            } => json!({ "type": "error", "generation": generation, "message": message }),
            WorkerEvent::Unloaded => json!({ "type": "unloaded" }),
        };
        write_c_string(out_buf, out_len, &payload.to_string())
    }))
    .unwrap_or(-1)
}

#[unsafe(no_mangle)]
pub extern "C" fn tv_catalog_json(out_buf: *mut c_char, out_len: usize) -> i32 {
    catch_unwind(|| {
        let json = include_str!("../../../catalog/tinyasr-packs.json");
        write_c_string(out_buf, out_len, json)
    })
    .unwrap_or(-1)
}

#[unsafe(no_mangle)]
pub extern "C" fn tv_install_entry(
    entry_id: *const c_char,
    src_gz_path: *const c_char,
    dest_dir: *const c_char,
    err_buf: *mut c_char,
    err_len: usize,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        let result = (|| -> Result<(), String> {
            let id = cstr_to_str(entry_id, "entry_id")?;
            let src = Path::new(cstr_to_str(src_gz_path, "src_gz_path")?);
            let dest = Path::new(cstr_to_str(dest_dir, "dest_dir")?);
            let catalog = Catalog::official()?;
            if let Some(asset) = catalog
                .required_assets
                .iter()
                .chain(catalog.optional_assets.iter())
                .find(|a| a.id == id)
            {
                pack::install_asset(src, dest, asset, &catalog.model_revision)
                    .map_err(|e| e.to_string())?;
                return Ok(());
            }
            if let Some(model) = catalog.packs.iter().find(|p| p.id == id) {
                pack::install_pack(src, dest, model, &catalog.model_revision)
                    .map_err(|e| e.to_string())?;
                return Ok(());
            }
            Err(format!("unknown catalog entry: {id}"))
        })();
        match result {
            Ok(()) => 0,
            Err(message) => {
                write_err(err_buf, err_len, &message);
                -1
            }
        }
    }))
    .unwrap_or_else(|_| {
        write_err(err_buf, err_len, "panic in tv_install_entry");
        -1
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn tv_installed_packs_json(
    models_dir: *const c_char,
    out_buf: *mut c_char,
    out_len: usize,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        let Ok(models_dir) = cstr_to_str(models_dir, "models_dir") else {
            return -1;
        };
        let Ok(catalog) = Catalog::official() else {
            return -1;
        };
        let packs = catalog.installed_pack_ids(Path::new(models_dir));
        let Ok(encoded) = serde_json::to_string(&packs) else {
            return -1;
        };
        write_c_string(out_buf, out_len, &encoded)
    }))
    .unwrap_or(-1)
}

#[unsafe(no_mangle)]
pub extern "C" fn tv_installed_languages_json(
    models_dir: *const c_char,
    out_buf: *mut c_char,
    out_len: usize,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        let Ok(models_dir) = cstr_to_str(models_dir, "models_dir") else {
            return -1;
        };
        let Ok(catalog) = Catalog::official() else {
            return -1;
        };
        let languages = catalog.installed_languages(Path::new(models_dir));
        let Ok(encoded) = serde_json::to_string(&languages) else {
            return -1;
        };
        write_c_string(out_buf, out_len, &encoded)
    }))
    .unwrap_or(-1)
}

#[unsafe(no_mangle)]
pub extern "C" fn tv_detect_installed_language(
    models_dir: *const c_char,
    samples: *const i16,
    sample_count: usize,
    sample_rate: u32,
    min_probability: f32,
    out_buf: *mut c_char,
    out_len: usize,
    err_buf: *mut c_char,
    err_len: usize,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if samples.is_null() || sample_count == 0 {
            write_err(err_buf, err_len, "empty audio buffer");
            return -1;
        }
        let result = (|| -> Result<Option<(String, f32)>, String> {
            let models_dir = cstr_to_str(models_dir, "models_dir")?;
            let catalog = Catalog::official()?;
            // SAFETY: Checked non-null and non-zero length above.
            let raw = unsafe { slice::from_raw_parts(samples, sample_count) };
            let mut norm = AudioNormalizer::new(sample_rate, 1).map_err(|e| e.to_string())?;
            let mut pcm = Vec::new();
            for chunk in raw.chunks(sample_rate as usize) {
                pcm.extend(norm.push_pcm16(chunk).map_err(|e| e.to_string())?);
            }
            recognition::detect_installed_language(
                &catalog,
                Path::new(models_dir),
                &pcm,
                min_probability,
            )
            .map_err(|e| e.to_string())
        })();
        match result {
            Ok(Some((lang, _prob))) => write_c_string(out_buf, out_len, &lang),
            Ok(None) => 0,
            Err(message) => {
                write_err(err_buf, err_len, &message);
                -1
            }
        }
    }))
    .unwrap_or_else(|_| {
        write_err(err_buf, err_len, "panic in tv_detect_installed_language");
        -1
    })
}

fn wav_to_16k_mono(path: &Path) -> Result<Vec<f32>, String> {
    let bytes = fs::read(path).map_err(|e| format!("read WAV: {e}"))?;
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("expected a RIFF WAVE file".into());
    }
    let mut format = None;
    let mut audio = None;
    let mut offset = 12usize;
    while offset.checked_add(8).is_some_and(|end| end <= bytes.len()) {
        let id = &bytes[offset..offset + 4];
        let size = u32::from_le_bytes(
            bytes[offset + 4..offset + 8]
                .try_into()
                .map_err(|_| "bad WAV header")?,
        ) as usize;
        let start = offset + 8;
        let end = start.checked_add(size).ok_or("invalid WAV chunk size")?;
        if end > bytes.len() {
            return Err("truncated WAV chunk".into());
        }
        if id == b"fmt " {
            if size < 16 {
                return Err("short WAV format chunk".into());
            }
            let f = &bytes[start..end];
            format = Some((
                u16::from_le_bytes(f[0..2].try_into().map_err(|_| "bad fmt")?),
                u16::from_le_bytes(f[2..4].try_into().map_err(|_| "bad fmt")?),
                u32::from_le_bytes(f[4..8].try_into().map_err(|_| "bad fmt")?),
                u16::from_le_bytes(f[14..16].try_into().map_err(|_| "bad fmt")?),
            ));
        } else if id == b"data" {
            audio = Some(&bytes[start..end]);
        }
        offset = end.checked_add(size & 1).ok_or("invalid WAV padding")?;
    }
    let (encoding, channels, rate, bits) = format.ok_or("missing WAV format chunk")?;
    if !matches!((encoding, bits), (1, 16) | (3, 32)) {
        return Err("expected PCM16 or float32 WAV".into());
    }
    let mut normalizer = AudioNormalizer::new(rate, usize::from(channels)).map_err(|e| e.to_string())?;
    let data = audio.ok_or("missing WAV data chunk")?;
    let bytes_per_sample = usize::from(bits / 8);
    let bytes_per_frame = bytes_per_sample * usize::from(channels);
    if !data.len().is_multiple_of(bytes_per_frame) {
        return Err("incomplete WAV audio frame".into());
    }
    let mut output = Vec::new();
    for chunk in data.chunks(rate as usize * bytes_per_frame) {
        if encoding == 1 {
            let samples: Vec<i16> = chunk
                .as_chunks::<2>()
                .0
                .iter()
                .map(|sample| i16::from_le_bytes(*sample))
                .collect();
            output.extend(normalizer.push_pcm16(&samples).map_err(|e| e.to_string())?);
        } else {
            let samples: Vec<f32> = chunk
                .as_chunks::<4>()
                .0
                .iter()
                .map(|sample| f32::from_le_bytes(*sample))
                .collect();
            output.extend(normalizer.push_f32(&samples).map_err(|e| e.to_string())?);
        }
    }
    Ok(output)
}

#[unsafe(no_mangle)]
pub extern "C" fn tv_transcribe_wav_file(
    models_dir: *const c_char,
    pack_id: *const c_char,
    lang: *const c_char,
    wav_path: *const c_char,
    out_buf: *mut c_char,
    out_len: usize,
    err_buf: *mut c_char,
    err_len: usize,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        let result = (|| -> Result<String, String> {
            let models_dir = cstr_to_str(models_dir, "models_dir")?;
            let pack_id = cstr_to_str(pack_id, "pack_id")?;
            let lang = cstr_to_str(lang, "lang")?;
            let wav_path = cstr_to_str(wav_path, "wav_path")?;
            let catalog = Catalog::official()?;
            let (model, vad) =
                catalog.verified_language_paths(pack_id, lang, Path::new(models_dir))?;
            let pcm = wav_to_16k_mono(Path::new(wav_path))?;
            recognition::decode_file(&model, &vad, lang, pcm.chunks(16_000).map(Vec::from), None)
                .map_err(|e| e.to_string())
        })();
        match result {
            Ok(text) => write_c_string(out_buf, out_len, &text),
            Err(message) => {
                write_err(err_buf, err_len, &message);
                -1
            }
        }
    }))
    .unwrap_or_else(|_| {
        write_err(err_buf, err_len, "panic in tv_transcribe_wav_file");
        -1
    })
}
