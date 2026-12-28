//! Offline TinyASR CLI spike. Inputs are an installed, uncompressed TZF and VAD and supported WAV audio.
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::thread;
use std::time::{Duration, Instant};

use tinyvoice_core::{
    audio::AudioNormalizer,
    catalog::Catalog,
    download, pack,
    process_worker::{self, ProcessWorker, ProcessWorkerConfig},
    recognition::{self, UpdateKind},
    worker::{CoreWorker, WorkerConfig, WorkerError, WorkerEvent},
};

fn worker_smoke(
    model: String,
    vad: String,
    lang: String,
    pcm: &[f32],
    cancel: bool,
    measure_grace: bool,
) -> Result<(), Box<dyn Error>> {
    if let Some(rss) = rss_kib() {
        println!("rss_baseline_kib: {rss}");
    }
    let worker = CoreWorker::new(WorkerConfig {
        idle_timeout: Some(Duration::ZERO),
        threads: 4,
        low_cpu: false,
        pin_big_cores: false,
    })?;
    let generation = worker
        .start(model.into(), vad.into(), lang)
        .map_err(|e| format!("worker start: {e:?}"))?;
    for (index, samples) in pcm.chunks(1_600).enumerate() {
        if cancel && index == 10 {
            worker
                .cancel(generation)
                .map_err(|e| format!("worker cancel: {e:?}"))?;
            break;
        }
        loop {
            match worker.feed(generation, samples.to_vec()) {
                Ok(()) => break,
                Err(WorkerError::QueueFull) => thread::sleep(Duration::from_millis(2)),
                Err(error) => return Err(format!("worker feed: {error:?}").into()),
            }
        }
    }
    if !cancel {
        worker
            .stop(generation)
            .map_err(|e| format!("worker stop: {e:?}"))?;
    }
    let deadline = Instant::now() + Duration::from_secs(45);
    let mut finished = false;
    let mut unloaded = false;
    while Instant::now() < deadline && !(finished && unloaded) {
        match worker.try_event() {
            Some(WorkerEvent::Listening { generation: id }) if id == generation => {
                if let Some(rss) = rss_kib() {
                    println!("rss_loaded_kib: {rss}");
                }
            }
            Some(WorkerEvent::Text {
                generation: id,
                kind,
                committed,
                tentative,
            }) if id == generation => {
                if kind == UpdateKind::Partial && (!committed.is_empty() || !tentative.is_empty()) {
                    println!("partial: {committed}{tentative}");
                }
            }
            Some(WorkerEvent::Final {
                generation: id,
                text,
            }) if id == generation => {
                if cancel || text.is_empty() {
                    return Err("unexpected empty or canceled worker final".into());
                }
                println!("final: {text}");
                finished = true;
            }
            Some(WorkerEvent::Canceled { generation: id }) if id == generation => {
                if !cancel {
                    return Err("worker canceled unexpectedly".into());
                }
                println!("canceled: {id}");
                finished = true;
            }
            Some(WorkerEvent::Error {
                generation: id,
                message,
            }) if id == generation => return Err(message.into()),
            Some(WorkerEvent::Unloaded) => {
                println!("unloaded: true");
                if let Some(rss) = rss_kib() {
                    println!("rss_after_unload_kib: {rss}");
                }
                unloaded = true;
            }
            Some(_) => {}
            None => thread::sleep(Duration::from_millis(10)),
        }
    }
    if !finished || !unloaded {
        return Err("worker did not finish and unload before the deadline".into());
    }
    if measure_grace {
        thread::sleep(Duration::from_secs(10));
        if let Some(rss) = rss_kib() {
            println!("rss_after_grace_kib: {rss}");
        }
    }
    Ok(())
}

fn rss_kib() -> Option<u64> {
    rss_kib_of("self")
}

fn rss_kib_of(proc_name: &str) -> Option<u64> {
    let status = fs::read_to_string(format!("/proc/{proc_name}/status")).ok()?;
    status.lines().find_map(|line| {
        line.strip_prefix("VmRSS:")?
            .split_whitespace()
            .next()?
            .parse()
            .ok()
    })
}

fn process_worker_smoke(
    models_dir: &Path,
    pack_id: &str,
    lang: &str,
    pcm: &[f32],
    cancel: bool,
    crash_test: bool,
) -> Result<(), Box<dyn Error>> {
    if let Some(rss) = rss_kib() {
        println!("host_rss_baseline_kib: {rss}");
    }
    let exe = std::env::current_exe()?;
    let worker = ProcessWorker::new(ProcessWorkerConfig {
        executable: exe,
        args: vec!["--mode".into(), "worker-stdio".into()],
        idle_timeout: Some(Duration::from_millis(250)),
        threads: 4,
    });
    println!("worker_alive_initial: {}", worker.is_process_alive());

    if crash_test {
        let gen1 = worker
            .start_installed(models_dir.to_path_buf(), pack_id, lang)
            .map_err(|e| format!("process worker start 1: {e:?}"))?;
        let pid1 = worker.worker_pid().ok_or("missing worker pid")?;
        let _ = std::process::Command::new("kill")
            .args(["-9", &pid1.to_string()])
            .status()?;
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut saw_error = false;
        while Instant::now() < deadline {
            match worker.recv_event_timeout(Duration::from_millis(50)) {
                Some(WorkerEvent::Error { generation, message }) if generation == gen1 => {
                    println!("crash_error: {message}");
                    saw_error = true;
                    break;
                }
                Some(WorkerEvent::Final { generation, .. }) if generation == gen1 => {
                    return Err("crashed worker must never emit Final".into());
                }
                _ => {}
            }
        }
        if !saw_error {
            return Err("did not observe worker crash error".into());
        }
        println!("worker_alive_after_crash: {}", worker.is_process_alive());
        let gen2 = worker
            .start_installed(models_dir.to_path_buf(), pack_id, lang)
            .map_err(|e| format!("process worker restart: {e:?}"))?;
        if gen2 <= gen1 {
            return Err("generation did not advance after worker crash".into());
        }
        for chunk in pcm.chunks(16_000) {
            worker
                .feed(gen2, chunk)
                .map_err(|e| format!("feed after restart: {e:?}"))?;
        }
        worker
            .stop(gen2)
            .map_err(|e| format!("stop after restart: {e:?}"))?;
        let deadline = Instant::now() + Duration::from_secs(45);
        let mut recovered_final = false;
        let mut unloaded = false;
        while Instant::now() < deadline && !(recovered_final && unloaded) {
            match worker.recv_event_timeout(Duration::from_millis(50)) {
                Some(WorkerEvent::Final { generation, text }) if generation == gen2 => {
                    if text.is_empty() {
                        return Err("empty final after restart".into());
                    }
                    println!("recovered_final: {text}");
                    recovered_final = true;
                }
                Some(WorkerEvent::Error { generation, message }) if generation == gen2 => {
                    return Err(message.into());
                }
                Some(WorkerEvent::Unloaded) => {
                    unloaded = true;
                }
                _ => {}
            }
        }
        if !recovered_final || !unloaded {
            return Err("process worker did not recover and unload".into());
        }
        println!("worker_alive_after_unload: {}", worker.is_process_alive());
        return Ok(());
    }

    let generation = worker
        .start_installed(models_dir.to_path_buf(), pack_id, lang)
        .map_err(|e| format!("process worker start: {e:?}"))?;
    let worker_pid = worker.worker_pid();
    for (index, samples) in pcm.chunks(16_000).enumerate() {
        if cancel && index == 1 {
            worker
                .cancel(generation)
                .map_err(|e| format!("process worker cancel: {e:?}"))?;
            break;
        }
        worker
            .feed(generation, samples)
            .map_err(|e| format!("process worker feed: {e:?}"))?;
    }
    if !cancel {
        worker
            .stop(generation)
            .map_err(|e| format!("process worker stop: {e:?}"))?;
    }
    let deadline = Instant::now() + Duration::from_secs(45);
    let mut finished = false;
    let mut unloaded = false;
    while Instant::now() < deadline && !(finished && unloaded) {
        match worker.recv_event_timeout(Duration::from_millis(50)) {
            Some(WorkerEvent::Listening { generation: id }) if id == generation => {
                if let Some(pid) = worker_pid
                    && let Some(rss) = rss_kib_of(&pid.to_string())
                {
                    println!("worker_rss_loaded_kib: {rss}");
                }
            }
            Some(WorkerEvent::Text {
                generation: id,
                kind,
                committed,
                tentative,
            }) if id == generation => {
                if kind == UpdateKind::Partial && (!committed.is_empty() || !tentative.is_empty()) {
                    println!("partial: {committed}{tentative}");
                }
            }
            Some(WorkerEvent::Final {
                generation: id,
                text,
            }) if id == generation => {
                if cancel || text.is_empty() {
                    return Err("unexpected empty or canceled process worker final".into());
                }
                println!("final: {text}");
                finished = true;
            }
            Some(WorkerEvent::Canceled { generation: id }) if id == generation => {
                if !cancel {
                    return Err("process worker canceled unexpectedly".into());
                }
                println!("canceled: {id}");
                finished = true;
            }
            Some(WorkerEvent::Error {
                generation: id,
                message,
            }) if id == generation => return Err(message.into()),
            Some(WorkerEvent::Unloaded) => {
                println!("unloaded: true");
                println!("worker_alive_after_unload: {}", worker.is_process_alive());
                if let Some(rss) = rss_kib() {
                    println!("host_rss_after_unload_kib: {rss}");
                }
                unloaded = true;
            }
            _ => {}
        }
    }
    if !finished || !unloaded || worker.is_process_alive() {
        return Err("process worker did not finish and exit on idle".into());
    }
    Ok(())
}

fn arg(name: &str) -> Result<String, Box<dyn Error>> {
    let mut args = std::env::args();
    while let Some(value) = args.next() {
        if value == name {
            return args
                .next()
                .ok_or_else(|| format!("missing value for {name}").into());
        }
    }
    Err(format!("missing {name}").into())
}

fn optional_arg(name: &str) -> Option<String> {
    let mut args = std::env::args();
    while let Some(value) = args.next() {
        if value == name {
            return args.next();
        }
    }
    None
}

fn wav_to_16k_mono(path: &Path) -> Result<Vec<f32>, Box<dyn Error>> {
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
                return Err("short WAV format chunk".into());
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
    let (encoding, channels, rate, bits) = format.ok_or("missing WAV format chunk")?;
    if !matches!((encoding, bits), (1, 16) | (3, 32)) {
        return Err("expected PCM16 or float32 WAV".into());
    }
    let mut normalizer = AudioNormalizer::new(rate, usize::from(channels))?;
    let data = audio.ok_or("missing WAV data chunk")?;
    let bytes_per_sample = usize::from(bits / 8);
    let bytes_per_frame = bytes_per_sample * usize::from(channels);
    if data.len() % bytes_per_frame != 0 {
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
            output.extend(normalizer.push_pcm16(&samples)?);
        } else {
            let samples: Vec<f32> = chunk
                .as_chunks::<4>()
                .0
                .iter()
                .map(|sample| f32::from_le_bytes(*sample))
                .collect();
            output.extend(normalizer.push_f32(&samples)?);
        }
    }
    Ok(output)
}

fn main() -> Result<(), Box<dyn Error>> {
    let mode = arg("--mode")?;
    if mode == "worker-stdio" {
        return process_worker::run_stdio_worker(&Catalog::official()?);
    }
    if mode == "process-worker-live"
        || mode == "process-worker-cancel"
        || mode == "process-worker-crash"
    {
        let directory = arg("--installed-dir")?;
        let pack_id = arg("--pack-id")?;
        let lang = arg("--lang")?;
        let wav = arg("--wav")?;
        let pcm = wav_to_16k_mono(Path::new(&wav))?;
        println!(
            "tinyasr=10 language={lang} seconds={:.2}",
            pcm.len() as f32 / 16_000.0
        );
        return process_worker_smoke(
            Path::new(&directory),
            &pack_id,
            &lang,
            &pcm,
            mode == "process-worker-cancel",
            mode == "process-worker-crash",
        );
    }
    if mode == "process-worker-stress" {
        let directory = arg("--installed-dir")?;
        let en_wav = arg("--en-wav")?;
        let ml_wav = arg("--ml-wav")?;
        let cycles = optional_arg("--cycles")
            .map(|value| value.parse::<usize>())
            .transpose()?
            .unwrap_or(50);
        let en_pcm = wav_to_16k_mono(Path::new(&en_wav))?;
        let ml_pcm = wav_to_16k_mono(Path::new(&ml_wav))?;
        let baseline = rss_kib().unwrap_or(0);
        let worker = ProcessWorker::new(ProcessWorkerConfig {
            executable: std::env::current_exe()?,
            args: vec!["--mode".into(), "worker-stdio".into()],
            idle_timeout: Some(Duration::from_secs(60)),
            threads: 4,
        });
        let mut peak_worker_rss = 0u64;
        let mut cycle1_host_rss = 0u64;
        let mut first_en = None;
        let mut first_ml = None;
        let mut en_diffs = 0usize;
        let mut ml_diffs = 0usize;
        for cycle in 0..cycles {
            let is_ml = cycle % 2 == 1;
            let (pack_id, lang, pcm) = if is_ml {
                ("ta-te-kn-ml", "ml", &ml_pcm)
            } else {
                ("en-ru-uk", "en", &en_pcm)
            };
            let generation = worker
                .start_installed(PathBuf::from(&directory), pack_id, lang)
                .map_err(|e| format!("stress cycle {cycle} start: {e:?}"))?;
            for chunk in pcm.chunks(16_000) {
                worker
                    .feed(generation, chunk)
                    .map_err(|e| format!("stress cycle {cycle} feed: {e:?}"))?;
            }
            worker
                .stop(generation)
                .map_err(|e| format!("stress cycle {cycle} stop: {e:?}"))?;
            let pid = worker.worker_pid();
            let deadline = Instant::now() + Duration::from_secs(45);
            let mut got_final = None;
            while Instant::now() < deadline {
                match worker.recv_event_timeout(Duration::from_millis(50)) {
                    Some(WorkerEvent::Listening { generation: id }) if id == generation => {
                        if let Some(pid) = pid
                            && let Some(rss) = rss_kib_of(&pid.to_string())
                        {
                            peak_worker_rss = peak_worker_rss.max(rss);
                        }
                    }
                    Some(WorkerEvent::Final {
                        generation: id,
                        text,
                    }) if id == generation => {
                        got_final = Some(text);
                        break;
                    }
                    Some(WorkerEvent::Error {
                        generation: id,
                        message,
                    }) if id == generation => return Err(message.into()),
                    _ => {}
                }
            }
            let text = got_final.ok_or_else(|| format!("stress cycle {cycle} missing final"))?;
            if text.is_empty() {
                return Err(format!("stress cycle {cycle} empty final").into());
            }
            if is_ml {
                if !text.chars().any(|c| ('\u{0d00}'..='\u{0d7f}').contains(&c)) {
                    return Err(format!("stress cycle {cycle} missing Malayalam script").into());
                }
                let first = first_ml.get_or_insert_with(|| text.clone());
                if *first != text {
                    if ml_diffs == 0 {
                        println!("ml_first_diff_cycle: {cycle}");
                        println!("ml_ref: {first}");
                        println!("ml_cur: {text}");
                    }
                    ml_diffs += 1;
                }
            } else {
                let first = first_en.get_or_insert_with(|| text.clone());
                if *first != text {
                    if en_diffs == 0 {
                        println!("en_first_diff_cycle: {cycle}");
                        println!("en_ref: {first}");
                        println!("en_cur: {text}");
                    }
                    en_diffs += 1;
                }
            }
            worker
                .unload_now()
                .map_err(|e| format!("stress cycle {cycle} unload: {e:?}"))?;
            if worker.is_process_alive() {
                return Err(format!("worker remained alive after cycle {cycle} unload").into());
            }
            if cycle == 0 {
                cycle1_host_rss = rss_kib().unwrap_or(0);
            }
        }
        let final_host_rss = rss_kib().unwrap_or(0);
        println!("cycles: {cycles}");
        println!("en_diffs: {en_diffs}");
        println!("ml_diffs: {ml_diffs}");
        println!("host_rss_baseline_kib: {baseline}");
        println!("host_rss_after_cycle1_kib: {cycle1_host_rss}");
        println!("host_rss_after_final_cycle_kib: {final_host_rss}");
        println!("peak_worker_rss_kib: {peak_worker_rss}");
        println!("worker_alive_after_unload: {}", worker.is_process_alive());
        return Ok(());
    }
    if mode == "file-progress" {
        let directory = arg("--installed-dir")?;
        let pack_id = arg("--pack-id")?;
        let lang = arg("--lang")?;
        let wav = arg("--wav")?;
        let (model, vad) =
            Catalog::official()?.verified_language_paths(&pack_id, &lang, Path::new(&directory))?;
        let pcm = wav_to_16k_mono(Path::new(&wav))?;
        let cancel_after = optional_arg("--cancel-after-chunks")
            .map(|value| value.parse::<usize>())
            .transpose()?;
        let cancel = AtomicBool::new(false);
        let total_samples = pcm.len();
        let mut seen = Vec::new();
        let result = recognition::decode_file_with_progress(
            &model,
            &vad,
            &lang,
            pcm.chunks(16_000).enumerate().map(|(index, chunk)| {
                if cancel_after.is_some_and(|limit| index >= limit) {
                    cancel.store(true, std::sync::atomic::Ordering::Release);
                }
                chunk.to_vec()
            }),
            total_samples,
            Some(&cancel),
            |progress| {
                seen.push(progress);
                println!("progress: {progress:.3}");
            },
        );
        match result {
            Ok(text) => {
                if seen.windows(2).any(|w| w[1] < w[0]) || seen.last().copied() != Some(1.0) {
                    return Err("file progress was not monotonic to 1.0".into());
                }
                println!("final: {text}");
                return Ok(());
            }
            Err(recognition::DecodeError::Canceled) if cancel_after.is_some() => {
                println!("canceled: true");
                return Ok(());
            }
            Err(error) => return Err(error.into()),
        }
    }
    if mode == "install" {
        let id = arg("--id")?;
        let source = arg("--from")?;
        let directory = arg("--to")?;
        let catalog = Catalog::official()?;
        let path = if let Some(asset) = catalog
            .required_assets
            .iter()
            .chain(catalog.optional_assets.iter())
            .find(|asset| asset.id == id)
        {
            pack::install_asset(
                Path::new(&source),
                Path::new(&directory),
                asset,
                &catalog.model_revision,
            )?
        } else if let Some(model) = catalog.packs.iter().find(|model| model.id == id) {
            pack::install_pack(
                Path::new(&source),
                Path::new(&directory),
                model,
                &catalog.model_revision,
            )?
        } else {
            return Err(format!("unknown official TinyASR pack or asset: {id}").into());
        };
        println!("installed: {}", path.display());
        return Ok(());
    }
    if mode == "download" {
        let id = arg("--id")?;
        let directory = arg("--to")?;
        let catalog = Catalog::official()?;
        let path = download::download_official(
            &catalog,
            &id,
            Path::new(&directory),
            &AtomicBool::new(false),
            |done, total| {
                if done == total {
                    eprintln!("downloaded {done}/{total} bytes");
                }
            },
        )?;
        println!("verified download: {}", path.display());
        return Ok(());
    }
    if mode == "installed-languages" {
        let directory = arg("--installed-dir")?;
        let catalog = Catalog::official()?;
        for language in catalog.installed_languages(Path::new(&directory)) {
            println!("installed: {language}");
        }
        return Ok(());
    }
    if mode == "detect-installed" {
        let directory = arg("--installed-dir")?;
        let wav = arg("--wav")?;
        let pcm = wav_to_16k_mono(Path::new(&wav))?;
        let min_probability = optional_arg("--min-probability")
            .map(|value| value.parse::<f32>())
            .transpose()?
            .unwrap_or(0.6);
        match recognition::detect_installed_language(
            &Catalog::official()?,
            Path::new(&directory),
            &pcm,
            min_probability,
        )? {
            Some((language, confidence)) => {
                println!("detected: {language} confidence={confidence:.3}")
            }
            None => println!("detected: none"),
        }
        return Ok(());
    }
    if mode == "detect" {
        let lid = arg("--lid")?;
        let vad = arg("--vad")?;
        let wav = arg("--wav")?;
        let candidates = arg("--candidates")?;
        let candidates: Vec<_> = candidates.split(',').collect();
        let pcm = wav_to_16k_mono(Path::new(&wav))?;
        let min_probability = optional_arg("--min-probability")
            .map(|value| value.parse::<f32>())
            .transpose()?
            .unwrap_or(0.6);
        match recognition::detect_language(
            Path::new(&lid),
            Path::new(&vad),
            &pcm,
            &candidates,
            min_probability,
        )? {
            Some((language, confidence)) => {
                println!("detected: {language} confidence={confidence:.3}")
            }
            None => println!("detected: none"),
        }
        return Ok(());
    }
    let (model, vad) = if let Some(directory) = optional_arg("--installed-dir") {
        let pack_id = arg("--pack-id")?;
        let lang = arg("--lang")?;
        let (model, vad) =
            Catalog::official()?.verified_language_paths(&pack_id, &lang, Path::new(&directory))?;
        (
            model.to_string_lossy().into_owned(),
            vad.to_string_lossy().into_owned(),
        )
    } else {
        (arg("--model")?, arg("--vad")?)
    };
    let wav = arg("--wav")?;
    let lang = arg("--lang")?;
    let pcm = wav_to_16k_mono(Path::new(&wav))?;
    println!(
        "tinyasr=10 language={lang} seconds={:.2}",
        pcm.len() as f32 / 16_000.0
    );
    if mode == "worker-live" || mode == "worker-cancel" {
        return worker_smoke(
            model,
            vad,
            lang,
            &pcm,
            mode == "worker-cancel",
            optional_arg("--measure-grace").is_some(),
        );
    }
    let result = match mode.as_str() {
        "live" => recognition::decode_live(
            Path::new(&model),
            Path::new(&vad),
            &lang,
            pcm.chunks(1_600).map(Vec::from),
            None,
            |kind, state| match kind {
                UpdateKind::Commit => println!("commit: {}", state.committed()),
                UpdateKind::Partial if !state.display().is_empty() => {
                    println!("partial: {}", state.display())
                }
                UpdateKind::Replace => println!("replace: {}", state.committed()),
                _ => {}
            },
        )?,
        "file" => recognition::decode_file(
            Path::new(&model),
            Path::new(&vad),
            &lang,
            pcm.chunks(16_000).map(Vec::from),
            None,
        )?,
        _ => return Err("--mode must be live or file".into()),
    };
    println!("final: {result}");
    Ok(())
}
