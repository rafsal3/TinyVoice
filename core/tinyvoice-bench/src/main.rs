//! Minimal TinyASR v10 benchmark harness for laptop and Android (adb).
//!
//! Measures load time, file-mode RTF, live first-partial / stop-to-final timing, and
//! process RSS/HWM without logging audio or transcripts unless `--show-text` is passed.
use std::error::Error;
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};
use tinyasr::{DEFAULT_BEAM, Event, Models, Options, Session, Transcription, Word};

const SAMPLE_RATE: usize = 16_000;
const LIVE_CHUNK_SAMPLES: usize = 1_600; // 100 ms
const FILE_CHUNK_SAMPLES: usize = 16_000; // 1 s

struct Config {
    model: String,
    vad: String,
    wav: String,
    lang: String,
    mode: String,
    threads: usize,
    beam: usize,
    low_cpu: bool,
    pin_big_cores: bool,
    realtime: bool,
    show_text: bool,
}

fn parse_args() -> Result<Config, Box<dyn Error>> {
    let mut model = None;
    let mut vad = None;
    let mut wav = None;
    let mut lang = None;
    let mut mode = String::from("file");
    let mut threads: Option<usize> = None;
    let mut beam = DEFAULT_BEAM;
    let mut low_cpu = false;
    let mut pin_big_cores = false;
    let mut realtime = false;
    let mut show_text = false;

    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--model" => model = Some(next_value(&mut args, "--model")?),
            "--vad" => vad = Some(next_value(&mut args, "--vad")?),
            "--wav" => wav = Some(next_value(&mut args, "--wav")?),
            "--lang" => lang = Some(next_value(&mut args, "--lang")?),
            "--mode" => mode = next_value(&mut args, "--mode")?,
            "--threads" => threads = Some(next_value(&mut args, "--threads")?.parse()?),
            "--beam" => beam = next_value(&mut args, "--beam")?.parse()?,
            "--low-cpu" => low_cpu = true,
            "--pin-big-cores" => pin_big_cores = true,
            "--realtime" => realtime = true,
            "--show-text" => show_text = true,
            "--help" | "-h" => {
                println!(
                    "usage: tinyvoice-bench --model PATH --vad PATH --wav WAV --lang CODE \
                     [--mode file|live] [--threads N] [--beam N] [--low-cpu] [--pin-big-cores] \
                     [--realtime] [--show-text]"
                );
                std::process::exit(0);
            }
            other => return Err(format!("unknown argument: {other}").into()),
        }
    }

    if mode != "file" && mode != "live" {
        return Err("--mode must be file or live".into());
    }
    Ok(Config {
        model: model.ok_or("missing --model")?,
        vad: vad.ok_or("missing --vad")?,
        wav: wav.ok_or("missing --wav")?,
        lang: lang.ok_or("missing --lang")?,
        mode,
        threads: threads.unwrap_or(0),
        beam: beam.max(1),
        low_cpu,
        pin_big_cores,
        realtime,
        show_text,
    })
}

fn next_value(args: &mut impl Iterator<Item = String>, flag: &str) -> Result<String, Box<dyn Error>> {
    args.next()
        .ok_or_else(|| format!("missing value for {flag}").into())
}

fn read_wav_16k_mono(path: &Path) -> Result<Vec<f32>, Box<dyn Error>> {
    let bytes = fs::read(path)?;
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("expected a RIFF WAVE file".into());
    }
    let mut format = None;
    let mut audio = None;
    let mut offset = 12usize;
    while offset.checked_add(8).is_some_and(|end| end <= bytes.len()) {
        let id = &bytes[offset..offset + 4];
        let size = u32::from_le_bytes(bytes[offset + 4..offset + 8].try_into()?) as usize;
        let start = offset + 8;
        let end = start.checked_add(size).ok_or("invalid WAV chunk size")?;
        if end > bytes.len() {
            return Err("truncated WAV chunk".into());
        }
        if id == b"fmt " {
            if size < 16 {
                return Err("short WAV fmt chunk".into());
            }
            let f = &bytes[start..end];
            format = Some((
                u16::from_le_bytes(f[0..2].try_into()?),
                u16::from_le_bytes(f[2..4].try_into()?),
                u32::from_le_bytes(f[4..8].try_into()?),
                u16::from_le_bytes(f[14..16].try_into()?),
            ));
        } else if id == b"data" {
            audio = Some(&bytes[start..end]);
        }
        offset = end.checked_add(size & 1).ok_or("invalid WAV padding")?;
    }
    let (encoding, channels, rate, bits) = format.ok_or("missing WAV fmt chunk")?;
    if rate != SAMPLE_RATE as u32 || channels != 1 || !matches!((encoding, bits), (1, 16) | (3, 32)) {
        return Err("benchmark expects 16 kHz mono PCM16 or float32 WAV".into());
    }
    let data = audio.ok_or("missing WAV data chunk")?;
    let samples = if encoding == 1 {
        if !data.len().is_multiple_of(2) {
            return Err("incomplete PCM16 sample".into());
        }
        data.as_chunks::<2>()
            .0
            .iter()
            .map(|b| i16::from_le_bytes(*b) as f32 / 32768.0)
            .collect::<Vec<f32>>()
    } else {
        if !data.len().is_multiple_of(4) {
            return Err("incomplete float32 sample".into());
        }
        data.as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b))
            .collect::<Vec<f32>>()
    };
    if samples.iter().any(|s| !s.is_finite() || !(-1.0..=1.0).contains(s)) {
        return Err("WAV contains out-of-range or non-finite samples".into());
    }
    Ok(samples)
}

fn proc_status_kib(key: &str) -> Option<u64> {
    let status = fs::read_to_string("/proc/self/status").ok()?;
    status.lines().find_map(|line| {
        line.strip_prefix(key)?
            .split_whitespace()
            .next()?
            .parse()
            .ok()
    })
}

/// Pins the calling thread to big CPU cores using `/sys/devices/system/cpu/cpu*/cpu_capacity`,
/// matching the guidance in `tinyasr.h`. Returns `(total_cpus_with_cap, big_core_count, pinned)`.
#[cfg(any(target_os = "linux", target_os = "android"))]
fn pin_to_big_cores() -> (usize, usize, bool) {
    let mut caps = Vec::new();
    for cpu in 0..128usize {
        let path = format!("/sys/devices/system/cpu/cpu{cpu}/cpu_capacity");
        let Ok(text) = fs::read_to_string(path) else {
            break;
        };
        let cap: u64 = text.trim().parse().unwrap_or(0);
        caps.push((cpu, cap));
    }
    let Some(max_cap) = caps.iter().map(|(_, cap)| *cap).max().filter(|c| *c > 0) else {
        return (0, 0, false);
    };
    let big: Vec<usize> = caps
        .iter()
        .filter(|(_, cap)| cap.saturating_mul(10) >= max_cap.saturating_mul(9))
        .map(|(cpu, _)| *cpu)
        .collect();
    if big.is_empty() {
        return (caps.len(), 0, false);
    }
    // SAFETY: `cpu_set` is initialized via `CPU_ZERO` before adding valid CPU indices (< CPU_SETSIZE).
    let rc = unsafe {
        let mut set = std::mem::MaybeUninit::<libc::cpu_set_t>::zeroed().assume_init();
        libc::CPU_ZERO(&mut set);
        for &cpu in &big {
            if cpu < libc::CPU_SETSIZE as usize {
                libc::CPU_SET(cpu, &mut set);
            }
        }
        libc::sched_setaffinity(0, std::mem::size_of::<libc::cpu_set_t>(), &set)
    };
    (caps.len(), big.len(), rc == 0)
}

#[cfg(not(any(target_os = "linux", target_os = "android")))]
fn pin_to_big_cores() -> (usize, usize, bool) {
    (0, 0, false)
}

fn append_words(out: &mut String, words: &[Word], has_prefix: bool) {
    for word in words {
        if (has_prefix || !out.is_empty()) && !word.join {
            out.push(' ');
        }
        out.push_str(&word.text);
    }
}

fn has_expected_script(lang: &str, text: &str) -> bool {
    if text.trim().is_empty() {
        return false;
    }
    if lang == "ml" {
        text.chars().any(|c| ('\u{0d00}'..='\u{0d7f}').contains(&c))
    } else {
        true
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let cfg = parse_args()?;
    let (cap_cpus, big_cores, pinned) = if cfg.pin_big_cores {
        pin_to_big_cores()
    } else {
        (0, 0, false)
    };
    let threads = if cfg.threads > 0 {
        cfg.threads
    } else if pinned && big_cores > 0 {
        big_cores
    } else {
        4
    };

    let pcm = read_wav_16k_mono(Path::new(&cfg.wav))?;
    let audio_secs = pcm.len() as f64 / SAMPLE_RATE as f64;
    let pack_name = Path::new(&cfg.model)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();

    println!("api_version={}", tinyasr::version());
    println!("arch={}", std::env::consts::ARCH);
    println!("os={}", std::env::consts::OS);
    println!("mode={}", cfg.mode);
    println!("pack={pack_name}");
    println!("lang={}", cfg.lang);
    println!("threads={threads}");
    println!("beam={}", cfg.beam);
    println!("low_cpu={}", cfg.low_cpu);
    println!("cap_cpus={cap_cpus}");
    println!("big_cores={big_cores}");
    println!("pinned_to_big_cores={pinned}");
    println!("realtime={}", cfg.realtime);
    println!("audio_seconds={audio_secs:.3}");
    if let Some(rss) = proc_status_kib("VmRSS:") {
        println!("rss_baseline_kib={rss}");
    }

    let load_start = Instant::now();
    let mut models = Models::load_file(&cfg.model, &cfg.vad)
        .map_err(|e| format!("Models::load_file failed: {e}"))?;
    models.set_threads(threads);
    let load_ms = load_start.elapsed().as_secs_f64() * 1000.0;
    println!("load_ms={load_ms:.1}");
    if let Some(rss) = proc_status_kib("VmRSS:") {
        println!("rss_loaded_kib={rss}");
    }

    let final_text = if cfg.mode == "file" {
        let mut tx = Transcription::new(&models, &cfg.lang, cfg.beam)
            .map_err(|e| format!("Transcription::new failed: {e}"))?;
        let mut out = String::new();
        let decode_start = Instant::now();
        for chunk in pcm.chunks(FILE_CHUNK_SAMPLES) {
            tx.push(chunk);
            for words in tx.by_ref() {
                append_words(&mut out, &words, false);
            }
        }
        tx.finish();
        for words in tx {
            append_words(&mut out, &words, false);
        }
        let decode_ms = decode_start.elapsed().as_secs_f64() * 1000.0;
        let rtf = if audio_secs > 0.0 {
            (decode_ms / 1000.0) / audio_secs
        } else {
            0.0
        };
        println!("decode_ms={decode_ms:.1}");
        println!("rtf={rtf:.4}");
        out
    } else {
        let clock_origin = Instant::now();
        let opts = Options {
            clock: Some(Box::new(move || clock_origin.elapsed().as_secs_f64())),
            decode_rtf: 0.1,
            beam: cfg.beam,
            low_cpu: cfg.low_cpu,
        };
        let mut session = Session::new(&models, &cfg.lang, opts)
            .map_err(|e| format!("Session::new failed: {e}"))?;
        let mut committed = String::new();
        let mut tentative = String::new();
        let mut first_partial_wall_ms: Option<f64> = None;
        let mut first_partial_audio_ms: Option<f64> = None;
        let mut partial_count = 0usize;
        let mut fed_samples = 0usize;
        let start = Instant::now();

        for chunk in pcm.chunks(LIVE_CHUNK_SAMPLES) {
            if cfg.realtime {
                let target = Duration::from_secs_f64(fed_samples as f64 / SAMPLE_RATE as f64);
                if let Some(wait) = target.checked_sub(start.elapsed()) {
                    std::thread::sleep(wait);
                }
            }
            fed_samples += chunk.len();
            for event in session.push(chunk) {
                match event {
                    Event::Commit(words) => {
                        append_words(&mut committed, &words, false);
                        tentative.clear();
                    }
                    Event::Replace(words) => {
                        committed.clear();
                        append_words(&mut committed, &words, false);
                        tentative.clear();
                    }
                    Event::Partial { open, tail } => {
                        tentative.clear();
                        append_words(&mut tentative, &open, !committed.is_empty());
                        append_words(&mut tentative, &tail, !committed.is_empty());
                        if !committed.is_empty() || !tentative.is_empty() {
                            partial_count += 1;
                            if first_partial_wall_ms.is_none() {
                                first_partial_wall_ms =
                                    Some(start.elapsed().as_secs_f64() * 1000.0);
                                first_partial_audio_ms =
                                    Some(fed_samples as f64 * 1000.0 / SAMPLE_RATE as f64);
                            }
                        }
                    }
                    Event::Eou { .. } => {}
                }
            }
        }
        let finish_start = Instant::now();
        for event in session.finish() {
            match event {
                Event::Commit(words) => append_words(&mut committed, &words, false),
                Event::Replace(words) => {
                    committed.clear();
                    append_words(&mut committed, &words, false);
                }
                Event::Partial { .. } | Event::Eou { .. } => {}
            }
        }
        let stop_to_final_ms = finish_start.elapsed().as_secs_f64() * 1000.0;
        let total_live_ms = start.elapsed().as_secs_f64() * 1000.0;
        let rtf = if audio_secs > 0.0 {
            (total_live_ms / 1000.0) / audio_secs
        } else {
            0.0
        };
        println!("partial_count={partial_count}");
        if let Some(ms) = first_partial_wall_ms {
            println!("first_partial_wall_ms={ms:.1}");
        }
        if let Some(ms) = first_partial_audio_ms {
            println!("first_partial_audio_ms={ms:.1}");
        }
        println!("stop_to_final_ms={stop_to_final_ms:.1}");
        println!("total_live_ms={total_live_ms:.1}");
        println!("rtf={rtf:.4}");
        committed
    };

    let word_count = final_text.split_whitespace().count();
    let script_ok = has_expected_script(&cfg.lang, &final_text);
    println!("word_count={word_count}");
    println!("script_ok={script_ok}");
    if cfg.show_text {
        println!("text={final_text}");
    }

    drop(models);
    if let Some(rss) = proc_status_kib("VmRSS:") {
        println!("rss_after_drop_kib={rss}");
    }
    if let Some(hwm) = proc_status_kib("VmHWM:") {
        println!("rss_peak_kib={hwm}");
    }
    if !script_ok {
        return Err("benchmark produced empty or wrong-script transcript".into());
    }
    Ok(())
}
