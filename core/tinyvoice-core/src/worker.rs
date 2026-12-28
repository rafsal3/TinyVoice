//! A single owned TinyASR worker. Audio is bounded; cancellation invalidates the generation.
use crate::catalog::Catalog;
use crate::idle::IdlePolicy;
use crate::ipc::LanguageModelSpec;
use crate::mixed::{
    self, LIVE_LID_FIRST_VOICED_SAMPLES, LIVE_LID_SECOND_VOICED_SAMPLES, MIN_FINAL_VOICED_SAMPLES,
    SegmentEvent, VadSegmenter,
};
use crate::recognition::{self, TranscriptState, UpdateKind};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TryRecvError, TrySendError};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use tinyasr::{Models, Options, Session, Vad, lid};

const AUDIO_QUEUE_CHUNKS: usize = 64;
const CONTROL_QUEUE_COMMANDS: usize = 16;
const EVENT_QUEUE_CAPACITY: usize = 128;
type EventQueue = Arc<Mutex<VecDeque<WorkerEvent>>>;
type EventNotify = Arc<(Mutex<u64>, Condvar)>;

#[derive(Clone, Copy, Debug)]
pub struct WorkerConfig {
    pub idle_timeout: Option<Duration>,
    pub threads: usize,
    pub low_cpu: bool,
    pub pin_big_cores: bool,
}

impl WorkerConfig {
    pub fn desktop() -> Self {
        Self {
            idle_timeout: Some(Duration::from_secs(60)),
            threads: 4,
            low_cpu: false,
            pin_big_cores: false,
        }
    }

    pub fn android() -> Self {
        Self {
            idle_timeout: Some(Duration::from_secs(30)),
            threads: 2,
            low_cpu: true,
            pin_big_cores: true,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum WorkerError {
    Busy,
    StaleSession,
    QueueFull,
    Closed,
    InvalidAudio,
    Unavailable(String),
}

#[derive(Debug)]
pub enum WorkerEvent {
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelSpec {
    pub model: PathBuf,
    pub vad: PathBuf,
    pub lang: String,
}

enum Control {
    Start {
        generation: u64,
        model: PathBuf,
        vad: PathBuf,
        lang: String,
    },
    StartMixed {
        generation: u64,
        models: Vec<ModelSpec>,
        lid_path: PathBuf,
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

struct AudioPacket {
    generation: u64,
    sequence: u64,
    pcm: Vec<f32>,
}

#[derive(Default)]
struct FeedState {
    generation: Option<u64>,
    next_sequence: u64,
    stopping: bool,
}

pub struct CoreWorker {
    control: SyncSender<Control>,
    audio: SyncSender<AudioPacket>,
    events: EventQueue,
    event_notify: EventNotify,
    feed_state: Arc<Mutex<FeedState>>,
    next_generation: AtomicU64,
    canceled_generation: Arc<AtomicU64>,
    shutdown: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl CoreWorker {
    pub fn new(config: WorkerConfig) -> std::io::Result<Self> {
        let (control_tx, control_rx) = mpsc::sync_channel(CONTROL_QUEUE_COMMANDS);
        let (audio_tx, audio_rx) = mpsc::sync_channel(AUDIO_QUEUE_CHUNKS);
        let events = Arc::new(Mutex::new(VecDeque::with_capacity(EVENT_QUEUE_CAPACITY)));
        let event_notify = Arc::new((Mutex::new(0u64), Condvar::new()));
        let feed_state = Arc::new(Mutex::new(FeedState::default()));
        let canceled_generation = Arc::new(AtomicU64::new(0));
        let shutdown = Arc::new(AtomicBool::new(false));
        let state_for_thread = Arc::clone(&feed_state);
        let canceled_for_thread = Arc::clone(&canceled_generation);
        let shutdown_for_thread = Arc::clone(&shutdown);
        let events_for_thread = Arc::clone(&events);
        let notify_for_thread = Arc::clone(&event_notify);
        let thread = thread::Builder::new()
            .name("tinyvoice-asr".into())
            .spawn(move || {
                run_worker(
                    config,
                    control_rx,
                    audio_rx,
                    events_for_thread,
                    notify_for_thread,
                    state_for_thread,
                    canceled_for_thread,
                    shutdown_for_thread,
                );
            })?;
        Ok(Self {
            control: control_tx,
            audio: audio_tx,
            events,
            event_notify,
            feed_state,
            next_generation: AtomicU64::new(0),
            canceled_generation,
            shutdown,
            thread: Some(thread),
        })
    }

    pub fn start(&self, model: PathBuf, vad: PathBuf, lang: String) -> Result<u64, WorkerError> {
        let mut state = self.feed_state.lock().map_err(|_| WorkerError::Closed)?;
        if state.generation.is_some() {
            return Err(WorkerError::Busy);
        }
        let generation = self.next_generation.fetch_add(1, Ordering::Relaxed) + 1;
        state.generation = Some(generation);
        state.next_sequence = 0;
        state.stopping = false;
        match self.control.try_send(Control::Start {
            generation,
            model,
            vad,
            lang,
        }) {
            Ok(()) => Ok(generation),
            Err(error) => {
                state.generation = None;
                Err(send_error(error))
            }
        }
    }

    pub fn start_installed(
        &self,
        catalog: &Catalog,
        directory: &std::path::Path,
        pack_id: &str,
        language: &str,
    ) -> Result<u64, WorkerError> {
        let (model, vad) = catalog
            .verified_language_paths(pack_id, language, directory)
            .map_err(WorkerError::Unavailable)?;
        self.start(model, vad, language.to_owned())
    }

    /// Start a mixed-language session using verified language model specs and a TinyLID model.
    /// Falls back cleanly to single-language mode if `models` deduplicates to a single language.
    pub fn start_mixed(
        &self,
        models: Vec<ModelSpec>,
        lid_path: PathBuf,
    ) -> Result<u64, WorkerError> {
        let unique = mixed::dedup_by_lang(models, |spec| &spec.lang);
        if unique.is_empty() {
            return Err(WorkerError::Unavailable(
                "at least one language model is required".into(),
            ));
        }
        if unique.len() == 1 {
            let only = &unique[0];
            return self.start(only.model.clone(), only.vad.clone(), only.lang.clone());
        }
        let mut state = self.feed_state.lock().map_err(|_| WorkerError::Closed)?;
        if state.generation.is_some() {
            return Err(WorkerError::Busy);
        }
        let generation = self.next_generation.fetch_add(1, Ordering::Relaxed) + 1;
        state.generation = Some(generation);
        state.next_sequence = 0;
        state.stopping = false;
        match self.control.try_send(Control::StartMixed {
            generation,
            models: unique,
            lid_path,
        }) {
            Ok(()) => Ok(generation),
            Err(error) => {
                state.generation = None;
                Err(send_error(error))
            }
        }
    }

    /// Start a mixed-language session from verified catalog packs and `tiny-lid`.
    /// Falls back to single-language mode when `extra_models` is empty or deduplicates to one language.
    pub fn start_mixed_installed(
        &self,
        catalog: &Catalog,
        directory: &std::path::Path,
        primary_pack_id: &str,
        primary_lang: &str,
        extra_models: &[LanguageModelSpec],
    ) -> Result<u64, WorkerError> {
        let (primary_model, primary_vad) = catalog
            .verified_language_paths(primary_pack_id, primary_lang, directory)
            .map_err(WorkerError::Unavailable)?;
        let mut specs = Vec::with_capacity(1 + extra_models.len());
        specs.push(ModelSpec {
            model: primary_model,
            vad: primary_vad,
            lang: primary_lang.to_owned(),
        });
        for extra in extra_models {
            let (model, vad) = catalog
                .verified_language_paths(&extra.pack_id, &extra.lang, directory)
                .map_err(WorkerError::Unavailable)?;
            specs.push(ModelSpec {
                model,
                vad,
                lang: extra.lang.clone(),
            });
        }
        let unique = mixed::dedup_by_lang(specs, |spec| &spec.lang);
        if unique.len() == 1 {
            let only = &unique[0];
            return self.start(only.model.clone(), only.vad.clone(), only.lang.clone());
        }
        let lid_path = catalog
            .verified_asset_path("tiny-lid", directory)
            .map_err(WorkerError::Unavailable)?;
        self.start_mixed(unique, lid_path)
    }

    /// `QueueFull` is explicit backpressure: the platform must stop capture and cancel.
    pub fn feed(&self, generation: u64, pcm: Vec<f32>) -> Result<(), WorkerError> {
        recognition::check_chunk(&pcm).map_err(|_| WorkerError::InvalidAudio)?;
        let mut state = self.feed_state.lock().map_err(|_| WorkerError::Closed)?;
        if state.generation != Some(generation) || state.stopping {
            return Err(WorkerError::StaleSession);
        }
        let sequence = state.next_sequence + 1;
        match self.audio.try_send(AudioPacket {
            generation,
            sequence,
            pcm,
        }) {
            Ok(()) => {
                state.next_sequence = sequence;
                Ok(())
            }
            Err(error) => Err(send_error(error)),
        }
    }

    /// Finalization waits for every successfully queued audio packet through `last_sequence`.
    pub fn stop(&self, generation: u64) -> Result<(), WorkerError> {
        let mut state = self.feed_state.lock().map_err(|_| WorkerError::Closed)?;
        if state.generation != Some(generation) || state.stopping {
            return Err(WorkerError::StaleSession);
        }
        self.control
            .try_send(Control::Stop {
                generation,
                last_sequence: state.next_sequence,
            })
            .map_err(send_error)?;
        state.stopping = true;
        Ok(())
    }

    /// Invalidates a session immediately even if native loading or decoding has not returned yet.
    pub fn cancel(&self, generation: u64) -> Result<(), WorkerError> {
        let mut state = self.feed_state.lock().map_err(|_| WorkerError::Closed)?;
        if state.generation != Some(generation) {
            return Err(WorkerError::StaleSession);
        }
        state.stopping = true;
        self.canceled_generation
            .store(generation, Ordering::Release);
        let _ = self.control.try_send(Control::Cancel { generation });
        Ok(())
    }

    pub fn try_event(&self) -> Option<WorkerEvent> {
        self.events.lock().ok()?.pop_front()
    }

    pub fn recv_event_timeout(&self, timeout: Duration) -> Option<WorkerEvent> {
        if let Some(event) = self.try_event() {
            return Some(event);
        }
        let (lock, cvar) = &*self.event_notify;
        let guard = lock.lock().ok()?;
        let seen = *guard;
        let _ = cvar.wait_timeout_while(guard, timeout, |seq| *seq == seen);
        self.try_event()
    }

    pub fn unload_if_idle(&self) -> Result<(), WorkerError> {
        let state = self.feed_state.lock().map_err(|_| WorkerError::Closed)?;
        if state.generation.is_some() {
            return Err(WorkerError::Busy);
        }
        self.control.try_send(Control::Unload).map_err(send_error)
    }
}

impl Drop for CoreWorker {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Release);
        let _ = self.control.try_send(Control::Shutdown);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn send_error<T>(error: TrySendError<T>) -> WorkerError {
    match error {
        TrySendError::Full(_) => WorkerError::QueueFull,
        TrySendError::Disconnected(_) => WorkerError::Closed,
    }
}

fn clear_generation(state: &Arc<Mutex<FeedState>>, generation: u64) {
    if let Ok(mut state) = state.lock()
        && state.generation == Some(generation)
    {
        state.generation = None;
        state.stopping = false;
    }
}

fn emit(events: &EventQueue, notify: &EventNotify, event: WorkerEvent) {
    {
        let Ok(mut queue) = events.lock() else { return };
        if let WorkerEvent::Text {
            generation,
            kind: UpdateKind::Partial,
            ..
        } = &event
        {
            if let Some(WorkerEvent::Text {
                generation: previous,
                kind: UpdateKind::Partial,
                ..
            }) = queue.back()
                && previous == generation
            {
                queue.pop_back();
            }
            if queue.len() == EVENT_QUEUE_CAPACITY {
                return;
            }
        } else if queue.len() == EVENT_QUEUE_CAPACITY {
            if let Some(index) = queue.iter().position(|queued| {
                matches!(
                    queued,
                    WorkerEvent::Text {
                        kind: UpdateKind::Partial,
                        ..
                    }
                )
            }) {
                queue.remove(index);
            } else {
                queue.pop_front();
            }
        }
        queue.push_back(event);
    }
    let (lock, cvar) = &**notify;
    if let Ok(mut seq) = lock.lock() {
        *seq = seq.wrapping_add(1);
        cvar.notify_all();
    }
}

#[allow(clippy::too_many_arguments)]
fn run_worker(
    config: WorkerConfig,
    control: Receiver<Control>,
    audio: Receiver<AudioPacket>,
    events: EventQueue,
    event_notify: EventNotify,
    feed_state: Arc<Mutex<FeedState>>,
    canceled: Arc<AtomicU64>,
    shutdown: Arc<AtomicBool>,
) {
    let mut loaded_models: Vec<(PathBuf, PathBuf, Models)> = Vec::new();
    let mut loaded_lid: Option<(PathBuf, lid::Model)> = None;
    let mut loaded_vad: Option<(PathBuf, Vad)> = None;
    let mut idle = IdlePolicy::new(config.idle_timeout);
    let effective_threads = if config.pin_big_cores {
        let big = pin_to_big_cores();
        if big > 0 { big } else { config.threads.max(1) }
    } else {
        config.threads.max(1)
    };
    loop {
        if shutdown.load(Ordering::Acquire) {
            break;
        }
        if idle.unload_due(Instant::now()) {
            loaded_models.clear();
            loaded_lid = None;
            loaded_vad = None;
            let _ = idle.mark_unloaded();
            emit(&events, &event_notify, WorkerEvent::Unloaded);
        }
        let command = match control.recv_timeout(Duration::from_millis(20)) {
            Ok(command) => command,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => break,
        };
        match command {
            Control::Start {
                generation,
                model,
                vad,
                lang,
            } => {
                // Switching back to single-language drops extra mixed models and TinyLID immediately.
                loaded_lid = None;
                loaded_vad = None;
                let key = (model.clone(), vad.clone());
                loaded_models.retain(|(m, v, _)| m == &key.0 && v == &key.1);
                if loaded_models.is_empty() {
                    let _ = idle.mark_unloaded();
                    emit(&events, &event_notify, WorkerEvent::Loading { generation });
                    match Models::load_file(&model, &vad) {
                        Ok(mut loaded) => {
                            loaded.set_threads(effective_threads);
                            loaded_models.push((model, vad, loaded));
                            let _ = idle.mark_loaded(Instant::now());
                        }
                        Err(error) => {
                            clear_generation(&feed_state, generation);
                            emit(
                                &events,
                                &event_notify,
                                WorkerEvent::Error {
                                    generation,
                                    message: error.into(),
                                },
                            );
                            continue;
                        }
                    }
                }
                if canceled.load(Ordering::Acquire) == generation {
                    clear_generation(&feed_state, generation);
                    emit(&events, &event_notify, WorkerEvent::Canceled { generation });
                    continue;
                }
                let Ok(idle_generation) = idle.start() else {
                    clear_generation(&feed_state, generation);
                    emit(
                        &events,
                        &event_notify,
                        WorkerEvent::Error {
                            generation,
                            message: "model unavailable".into(),
                        },
                    );
                    continue;
                };
                emit(&events, &event_notify, WorkerEvent::Listening { generation });
                let outcome = run_session(
                    &loaded_models[0].2,
                    &lang,
                    generation,
                    config.low_cpu,
                    SessionIo {
                        control: &control,
                        audio: &audio,
                        events: &events,
                        event_notify: &event_notify,
                        canceled: &canceled,
                        shutdown: &shutdown,
                    },
                );
                let _ = idle.end(idle_generation, Instant::now());
                clear_generation(&feed_state, generation);
                emit_session_outcome(&events, &event_notify, generation, outcome, &shutdown);
                if shutdown.load(Ordering::Acquire) {
                    break;
                }
            }
            Control::StartMixed {
                generation,
                models: specs,
                lid_path,
            } => {
                let unique = mixed::dedup_by_lang(specs, |spec| &spec.lang);
                if unique.is_empty() {
                    clear_generation(&feed_state, generation);
                    emit(
                        &events,
                        &event_notify,
                        WorkerEvent::Error {
                            generation,
                            message: "at least one language model is required".into(),
                        },
                    );
                    continue;
                }
                let needed_keys: Vec<(PathBuf, PathBuf)> = unique
                    .iter()
                    .map(|spec| (spec.model.clone(), spec.vad.clone()))
                    .collect();
                let vad_path = unique[0].vad.clone();
                let has_all_models = needed_keys
                    .iter()
                    .all(|(m, v)| loaded_models.iter().any(|(lm, lv, _)| lm == m && lv == v));
                let has_lid = loaded_lid.as_ref().is_some_and(|(p, _)| p == &lid_path);
                let has_vad = loaded_vad.as_ref().is_some_and(|(p, _)| p == &vad_path);
                if !has_all_models || !has_lid || !has_vad {
                    emit(&events, &event_notify, WorkerEvent::Loading { generation });
                }
                loaded_models.retain(|(m, v, _)| {
                    needed_keys.iter().any(|(nm, nv)| nm == m && nv == v)
                });
                let mut load_err: Option<String> = None;
                let mut candidate_model_idx: Vec<usize> = Vec::with_capacity(unique.len());
                for spec in &unique {
                    if let Some(pos) = loaded_models
                        .iter()
                        .position(|(lm, lv, _)| lm == &spec.model && lv == &spec.vad)
                    {
                        candidate_model_idx.push(pos);
                    } else {
                        match Models::load_file(&spec.model, &spec.vad) {
                            Ok(mut loaded) => {
                                loaded.set_threads(effective_threads);
                                let pos = loaded_models.len();
                                loaded_models.push((spec.model.clone(), spec.vad.clone(), loaded));
                                candidate_model_idx.push(pos);
                            }
                            Err(error) => {
                                load_err = Some(error.into());
                                break;
                            }
                        }
                    }
                }
                if load_err.is_none() && !has_lid {
                    loaded_lid = None;
                    match lid::Model::from_file(&lid_path) {
                        Ok(mut lid_model) => {
                            lid_model.set_threads(effective_threads);
                            loaded_lid = Some((lid_path.clone(), lid_model));
                        }
                        Err(error) => load_err = Some(error.into()),
                    }
                }
                if load_err.is_none() && !has_vad {
                    loaded_vad = None;
                    match std::fs::read(&vad_path).map_err(|e| e.to_string()) {
                        Ok(bytes) => match Vad::from_onnx(&bytes) {
                            Ok(vad_model) => loaded_vad = Some((vad_path.clone(), vad_model)),
                            Err(error) => load_err = Some(error.into()),
                        },
                        Err(error) => load_err = Some(error),
                    }
                }
                if let Some(message) = load_err {
                    clear_generation(&feed_state, generation);
                    emit(
                        &events,
                        &event_notify,
                        WorkerEvent::Error {
                            generation,
                            message,
                        },
                    );
                    continue;
                }
                let _ = idle.mark_loaded(Instant::now());
                if canceled.load(Ordering::Acquire) == generation {
                    clear_generation(&feed_state, generation);
                    emit(&events, &event_notify, WorkerEvent::Canceled { generation });
                    continue;
                }
                let Ok(idle_generation) = idle.start() else {
                    clear_generation(&feed_state, generation);
                    emit(
                        &events,
                        &event_notify,
                        WorkerEvent::Error {
                            generation,
                            message: "model unavailable".into(),
                        },
                    );
                    continue;
                };
                emit(&events, &event_notify, WorkerEvent::Listening { generation });
                let candidates: Vec<(usize, &str)> = candidate_model_idx
                    .into_iter()
                    .zip(unique.iter().map(|spec| spec.lang.as_str()))
                    .collect();
                let outcome = run_mixed_session(
                    &loaded_models,
                    &candidates,
                    &loaded_lid.as_ref().expect("loaded above").1,
                    &loaded_vad.as_ref().expect("loaded above").1,
                    generation,
                    config.low_cpu,
                    SessionIo {
                        control: &control,
                        audio: &audio,
                        events: &events,
                        event_notify: &event_notify,
                        canceled: &canceled,
                        shutdown: &shutdown,
                    },
                );
                let _ = idle.end(idle_generation, Instant::now());
                clear_generation(&feed_state, generation);
                emit_session_outcome(&events, &event_notify, generation, outcome, &shutdown);
                if shutdown.load(Ordering::Acquire) {
                    break;
                }
            }
            Control::Stop { generation, .. } | Control::Cancel { generation } => {
                // A late control for a completed generation must not affect a later session.
                if canceled.load(Ordering::Acquire) == generation {
                    canceled.store(0, Ordering::Release);
                }
            }
            Control::Unload => {
                if !loaded_models.is_empty() || loaded_lid.is_some() || loaded_vad.is_some() {
                    loaded_models.clear();
                    loaded_lid = None;
                    loaded_vad = None;
                    let _ = idle.mark_unloaded();
                }
                emit(&events, &event_notify, WorkerEvent::Unloaded);
            }
            Control::Shutdown => break,
        }
    }
    drop(loaded_vad);
    drop(loaded_lid);
    drop(loaded_models);
}

fn emit_session_outcome(
    events: &EventQueue,
    event_notify: &EventNotify,
    generation: u64,
    outcome: SessionOutcome,
    shutdown: &AtomicBool,
) {
    match outcome {
        SessionOutcome::Final(text) => {
            emit(events, event_notify, WorkerEvent::Final { generation, text });
        }
        SessionOutcome::Canceled => {
            emit(events, event_notify, WorkerEvent::Canceled { generation });
        }
        SessionOutcome::Error(message) => {
            emit(
                events,
                event_notify,
                WorkerEvent::Error {
                    generation,
                    message,
                },
            );
        }
        SessionOutcome::Shutdown => {
            shutdown.store(true, Ordering::Release);
        }
    }
}

enum SessionOutcome {
    Final(String),
    Canceled,
    Error(String),
    Shutdown,
}

struct SessionIo<'a> {
    control: &'a Receiver<Control>,
    audio: &'a Receiver<AudioPacket>,
    events: &'a EventQueue,
    event_notify: &'a EventNotify,
    canceled: &'a AtomicU64,
    shutdown: &'a AtomicBool,
}

fn run_session(
    models: &Models,
    lang: &str,
    generation: u64,
    low_cpu: bool,
    io: SessionIo<'_>,
) -> SessionOutcome {
    let clock_origin = Instant::now();
    let options = Options {
        clock: Some(Box::new(move || clock_origin.elapsed().as_secs_f64())),
        decode_rtf: 0.1,
        beam: tinyasr::DEFAULT_BEAM,
        low_cpu,
    };
    let mut session = match Session::new(models, lang, options) {
        Ok(session) => session,
        Err(error) => return SessionOutcome::Error(error),
    };
    let mut transcript = TranscriptState::default();
    let mut sequence = 0u64;
    let mut samples = 0usize;
    let mut stop_at = None;
    let mut last_partial = Instant::now() - Duration::from_millis(100);
    loop {
        if io.shutdown.load(Ordering::Acquire) {
            return SessionOutcome::Shutdown;
        }
        if io.canceled.load(Ordering::Acquire) == generation {
            return SessionOutcome::Canceled;
        }
        loop {
            match io.control.try_recv() {
                Ok(Control::Stop {
                    generation: id,
                    last_sequence,
                }) if id == generation => stop_at = Some(last_sequence),
                Ok(Control::Cancel { generation: id }) if id == generation => {
                    return SessionOutcome::Canceled;
                }
                Ok(Control::Shutdown) => return SessionOutcome::Shutdown,
                Ok(Control::Start { generation: id, .. }) => {
                    emit(
                        io.events,
                        io.event_notify,
                        WorkerEvent::Error {
                            generation: id,
                            message: "another dictation is active".into(),
                        },
                    );
                }
                Ok(_) => {}
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return SessionOutcome::Shutdown,
            }
        }
        if stop_at.is_some_and(|last| sequence >= last) {
            break;
        }
        match io.audio.recv_timeout(Duration::from_millis(20)) {
            Ok(packet) if packet.generation == generation => {
                if packet.sequence != sequence + 1 {
                    return SessionOutcome::Error("audio sequence gap".into());
                }
                if recognition::check_chunk(&packet.pcm).is_err() {
                    return SessionOutcome::Error("invalid audio chunk".into());
                }
                sequence = packet.sequence;
                samples += packet.pcm.len();
                if samples > recognition::LIVE_MAX_SAMPLES {
                    return SessionOutcome::Error("dictation exceeds the 10-minute limit".into());
                }
                for event in session.push(&packet.pcm) {
                    if io.canceled.load(Ordering::Acquire) == generation {
                        return SessionOutcome::Canceled;
                    }
                    if let Some(kind) = transcript.apply(event)
                        && (kind != UpdateKind::Partial
                            || last_partial.elapsed() >= Duration::from_millis(100))
                    {
                        emit(
                            io.events,
                            io.event_notify,
                            WorkerEvent::Text {
                                generation,
                                kind,
                                committed: transcript.committed().into(),
                                tentative: transcript.tentative().into(),
                            },
                        );
                        if kind == UpdateKind::Partial {
                            last_partial = Instant::now();
                        }
                    }
                }
            }
            Ok(_) => {} // stale queued audio from a canceled or completed generation
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return SessionOutcome::Shutdown,
        }
    }
    if io.canceled.load(Ordering::Acquire) == generation {
        return SessionOutcome::Canceled;
    }
    for event in session.finish() {
        if io.canceled.load(Ordering::Acquire) == generation {
            return SessionOutcome::Canceled;
        }
        if let Some(kind) = transcript.apply(event) {
            emit(
                io.events,
                io.event_notify,
                WorkerEvent::Text {
                    generation,
                    kind,
                    committed: transcript.committed().into(),
                    tentative: transcript.tentative().into(),
                },
            );
        }
    }
    if io.canceled.load(Ordering::Acquire) == generation {
        return SessionOutcome::Canceled;
    }
    SessionOutcome::Final(transcript.finish().into())
}

fn make_live_preview_session<'m>(
    models: &'m Models,
    lang: &str,
    low_cpu: bool,
) -> Result<Session<'m>, String> {
    let clock_origin = Instant::now();
    let options = Options {
        clock: Some(Box::new(move || clock_origin.elapsed().as_secs_f64())),
        decode_rtf: 0.1,
        // Fast greedy live preview while segment is open; finalized segment uses full-context beam=4.
        beam: 1,
        low_cpu,
    };
    Session::new(models, lang, options)
}

fn poll_session_controls(
    generation: u64,
    io: &SessionIo<'_>,
    stop_at: &mut Option<u64>,
) -> Option<SessionOutcome> {
    if io.shutdown.load(Ordering::Acquire) {
        return Some(SessionOutcome::Shutdown);
    }
    if io.canceled.load(Ordering::Acquire) == generation {
        return Some(SessionOutcome::Canceled);
    }
    loop {
        match io.control.try_recv() {
            Ok(Control::Stop {
                generation: id,
                last_sequence,
            }) if id == generation => *stop_at = Some(last_sequence),
            Ok(Control::Cancel { generation: id }) if id == generation => {
                return Some(SessionOutcome::Canceled);
            }
            Ok(Control::Shutdown) => return Some(SessionOutcome::Shutdown),
            Ok(Control::Start { generation: id, .. })
            | Ok(Control::StartMixed { generation: id, .. }) => {
                emit(
                    io.events,
                    io.event_notify,
                    WorkerEvent::Error {
                        generation: id,
                        message: "another dictation is active".into(),
                    },
                );
            }
            Ok(_) => {}
            Err(TryRecvError::Empty) => break,
            Err(TryRecvError::Disconnected) => return Some(SessionOutcome::Shutdown),
        }
    }
    None
}

fn run_mixed_session<'m>(
    loaded_models: &'m [(PathBuf, PathBuf, Models)],
    candidates: &[(usize, &str)],
    lid_model: &lid::Model,
    vad: &Vad,
    generation: u64,
    low_cpu: bool,
    io: SessionIo<'_>,
) -> SessionOutcome {
    let candidate_codes: Vec<&str> = candidates.iter().map(|(_, lang)| *lang).collect();
    let mut segmenter = VadSegmenter::new();
    let mut committed = String::new();
    let mut sticky_idx = 0usize;
    let mut active_idx = 0usize;
    let mut live_session: Option<Session<'m>> = None;
    let mut live_transcript = TranscriptState::default();
    let mut live_seg_pcm = Vec::new();
    let mut live_voiced_samples = 0usize;
    let mut lid_stage = 0u8;
    let mut sequence = 0u64;
    let mut samples = 0usize;
    let mut stop_at = None;
    let mut last_partial = Instant::now() - Duration::from_millis(100);

    let emit_partial = |committed: &str, tentative: &str, last_partial: &mut Instant, force: bool| {
        if force || last_partial.elapsed() >= Duration::from_millis(100) {
            emit(
                io.events,
                io.event_notify,
                WorkerEvent::Text {
                    generation,
                    kind: UpdateKind::Partial,
                    committed: committed.into(),
                    tentative: tentative.into(),
                },
            );
            *last_partial = Instant::now();
        }
    };

    let finalize_segment = |seg: mixed::AudioSegment,
                            committed: &mut String,
                            sticky_idx: &mut usize,
                            active_idx: &mut usize,
                            live_transcript: &mut TranscriptState,
                            last_partial: &mut Instant|
     -> Result<(), SessionOutcome> {
        let had_tentative = !live_transcript.display().is_empty();
        *live_transcript = TranscriptState::default();
        if seg.voiced_samples < MIN_FINAL_VOICED_SAMPLES {
            if had_tentative {
                emit_partial(committed, "", last_partial, true);
            }
            return Ok(());
        }
        if io.canceled.load(Ordering::Acquire) == generation {
            return Err(SessionOutcome::Canceled);
        }
        let scores = mixed::score_candidates(lid_model, &seg.voiced_pcm, &candidate_codes);
        let decision = mixed::choose_candidate(&scores, *sticky_idx, seg.voiced_samples, false);
        if io.canceled.load(Ordering::Acquire) == generation {
            return Err(SessionOutcome::Canceled);
        }
        let (model_idx, lang) = candidates[decision.index];
        let decoded = mixed::decode_segment_full(
            &loaded_models[model_idx].2,
            lang,
            &seg.pcm,
            tinyasr::DEFAULT_BEAM,
            || io.canceled.load(Ordering::Acquire) == generation,
        );
        match decoded {
            Ok(text) => {
                if decision.confident {
                    *sticky_idx = decision.index;
                }
                *active_idx = *sticky_idx;
                if !text.is_empty() {
                    mixed::join_segments(committed, &text);
                    emit(
                        io.events,
                        io.event_notify,
                        WorkerEvent::Text {
                            generation,
                            kind: UpdateKind::Commit,
                            committed: committed.clone(),
                            tentative: String::new(),
                        },
                    );
                } else if had_tentative {
                    emit_partial(committed, "", last_partial, true);
                }
                Ok(())
            }
            Err(recognition::DecodeError::Canceled) => Err(SessionOutcome::Canceled),
            Err(error) => Err(SessionOutcome::Error(error.to_string())),
        }
    };

    loop {
        if let Some(outcome) = poll_session_controls(generation, &io, &mut stop_at) {
            return outcome;
        }
        if stop_at.is_some_and(|last| sequence >= last) {
            break;
        }
        match io.audio.recv_timeout(Duration::from_millis(20)) {
            Ok(packet) if packet.generation == generation => {
                if packet.sequence != sequence + 1 {
                    return SessionOutcome::Error("audio sequence gap".into());
                }
                if recognition::check_chunk(&packet.pcm).is_err() {
                    return SessionOutcome::Error("invalid audio chunk".into());
                }
                sequence = packet.sequence;
                samples += packet.pcm.len();
                if samples > recognition::LIVE_MAX_SAMPLES {
                    return SessionOutcome::Error("dictation exceeds the 10-minute limit".into());
                }
                let seg_events = segmenter.push(vad, &packet.pcm);
                for event in seg_events {
                    if io.canceled.load(Ordering::Acquire) == generation {
                        return SessionOutcome::Canceled;
                    }
                    match event {
                        SegmentEvent::Onset {
                            pcm,
                            voiced_samples,
                        } => {
                            let (model_idx, lang) = candidates[active_idx];
                            match make_live_preview_session(&loaded_models[model_idx].2, lang, low_cpu)
                            {
                                Ok(mut session) => {
                                    live_transcript = TranscriptState::default();
                                    live_seg_pcm.clear();
                                    live_seg_pcm.extend_from_slice(&pcm);
                                    live_voiced_samples = voiced_samples;
                                    lid_stage = 0;
                                    let mut changed = false;
                                    for part in pcm.chunks(recognition::SAMPLE_RATE) {
                                        for ev in session.push(part) {
                                            changed |= live_transcript.apply(ev).is_some();
                                        }
                                    }
                                    live_session = Some(session);
                                    if changed {
                                        emit_partial(
                                            &committed,
                                            &live_transcript.display(),
                                            &mut last_partial,
                                            false,
                                        );
                                    }
                                }
                                Err(message) => return SessionOutcome::Error(message),
                            }
                        }
                        SegmentEvent::Audio {
                            pcm,
                            voiced_samples,
                        } => {
                            live_seg_pcm.extend_from_slice(&pcm);
                            live_voiced_samples += voiced_samples;
                            let mut switched = false;
                            let should_probe = (lid_stage == 0
                                && live_voiced_samples >= LIVE_LID_FIRST_VOICED_SAMPLES)
                                || (lid_stage == 1
                                    && live_voiced_samples >= LIVE_LID_SECOND_VOICED_SAMPLES);
                            if should_probe {
                                lid_stage += 1;
                                let scores = mixed::score_candidates(
                                    lid_model,
                                    segmenter.current_voiced_pcm(),
                                    &candidate_codes,
                                );
                                let decision = mixed::choose_candidate(
                                    &scores,
                                    active_idx,
                                    live_voiced_samples,
                                    true,
                                );
                                if io.canceled.load(Ordering::Acquire) == generation {
                                    return SessionOutcome::Canceled;
                                }
                                if decision.switched {
                                    active_idx = decision.index;
                                    let (model_idx, lang) = candidates[active_idx];
                                    match make_live_preview_session(
                                        &loaded_models[model_idx].2,
                                        lang,
                                        low_cpu,
                                    ) {
                                        Ok(mut session) => {
                                            live_transcript = TranscriptState::default();
                                            for part in live_seg_pcm.chunks(recognition::SAMPLE_RATE)
                                            {
                                                if io.canceled.load(Ordering::Acquire) == generation
                                                {
                                                    return SessionOutcome::Canceled;
                                                }
                                                for ev in session.push(part) {
                                                    let _ = live_transcript.apply(ev);
                                                }
                                            }
                                            live_session = Some(session);
                                            switched = true;
                                            emit_partial(
                                                &committed,
                                                &live_transcript.display(),
                                                &mut last_partial,
                                                true,
                                            );
                                        }
                                        Err(message) => return SessionOutcome::Error(message),
                                    }
                                }
                            }
                            if !switched && let Some(session) = live_session.as_mut() {
                                let mut changed = false;
                                for part in pcm.chunks(recognition::SAMPLE_RATE) {
                                    for ev in session.push(part) {
                                        changed |= live_transcript.apply(ev).is_some();
                                    }
                                }
                                if changed {
                                    emit_partial(
                                        &committed,
                                        &live_transcript.display(),
                                        &mut last_partial,
                                        false,
                                    );
                                }
                            }
                        }
                        SegmentEvent::Sealed(seg) => {
                            live_session = None;
                            live_seg_pcm.clear();
                            live_voiced_samples = 0;
                            lid_stage = 0;
                            if let Err(outcome) = finalize_segment(
                                seg,
                                &mut committed,
                                &mut sticky_idx,
                                &mut active_idx,
                                &mut live_transcript,
                                &mut last_partial,
                            ) {
                                return outcome;
                            }
                        }
                    }
                }
            }
            Ok(_) => {}
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return SessionOutcome::Shutdown,
        }
    }
    if io.canceled.load(Ordering::Acquire) == generation {
        return SessionOutcome::Canceled;
    }
    drop(live_session);
    live_seg_pcm.clear();
    if let Some(seg) = segmenter.finish()
        && let Err(outcome) = finalize_segment(
            seg,
            &mut committed,
            &mut sticky_idx,
            &mut active_idx,
            &mut live_transcript,
            &mut last_partial,
        )
    {
        return outcome;
    }
    if io.canceled.load(Ordering::Acquire) == generation {
        return SessionOutcome::Canceled;
    }
    SessionOutcome::Final(committed)
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn pin_to_big_cores() -> usize {
    let mut caps = Vec::new();
    for cpu in 0..128usize {
        let path = format!("/sys/devices/system/cpu/cpu{cpu}/cpu_capacity");
        let Ok(text) = std::fs::read_to_string(path) else {
            break;
        };
        let cap: u64 = text.trim().parse().unwrap_or(0);
        caps.push((cpu, cap));
    }
    let Some(max_cap) = caps.iter().map(|(_, cap)| *cap).max().filter(|c| *c > 0) else {
        return 0;
    };
    let big: Vec<usize> = caps
        .iter()
        .filter(|(_, cap)| cap.saturating_mul(10) >= max_cap.saturating_mul(9))
        .map(|(cpu, _)| *cpu)
        .collect();
    if big.is_empty() {
        return 0;
    }
    // SAFETY: `set` is zeroed via `CPU_ZERO` and populated only with valid CPU indices (< CPU_SETSIZE).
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
    if rc == 0 { big.len() } else { 0 }
}

#[cfg(not(any(target_os = "linux", target_os = "android")))]
fn pin_to_big_cores() -> usize {
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_load_releases_generation_before_reporting_error() {
        let worker = CoreWorker::new(WorkerConfig::desktop()).unwrap();
        let missing =
            std::env::temp_dir().join(format!("tinyvoice-missing-model-{}", std::process::id()));
        let first = worker
            .start(missing.clone(), missing.clone(), "en".into())
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut failed = false;
        while Instant::now() < deadline {
            if let Some(WorkerEvent::Error { generation, .. }) = worker.try_event()
                && generation == first
            {
                failed = true;
                break;
            }
            thread::sleep(Duration::from_millis(1));
        }
        assert!(failed, "missing model should report an error");
        assert!(worker.start(missing.clone(), missing, "en".into()).is_ok());
    }

    #[test]
    fn event_mailbox_is_bounded_and_retains_final() {
        let events = Arc::new(Mutex::new(VecDeque::new()));
        let notify = Arc::new((Mutex::new(0u64), Condvar::new()));
        for generation in 1..=EVENT_QUEUE_CAPACITY as u64 {
            emit(&events, &notify, WorkerEvent::Loading { generation });
        }
        emit(
            &events,
            &notify,
            WorkerEvent::Final {
                generation: 500,
                text: "done".into(),
            },
        );
        let queue = events.lock().unwrap();
        assert_eq!(queue.len(), EVENT_QUEUE_CAPACITY);
        assert!(matches!(
            queue.back(),
            Some(WorkerEvent::Final {
                generation: 500,
                ..
            })
        ));
    }
}
