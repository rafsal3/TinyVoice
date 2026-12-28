mod audio;
mod history;
mod kde_shortcut;
mod paste;
mod settings;
mod state;
mod wayland_paste;

use crate::history::HistoryEntry;
use crate::paste::{PasteOutcome, PasteToolReport};
use crate::settings::{AppSettings, OverlayStyle};
use crate::state::{ActiveDictation, AppState, CatalogItemView, SessionPhase, StatusSnapshot};
use serde::Serialize;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use tauri_plugin_autostart::ManagerExt as AutostartExt;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use tinyvoice_core::download;
use tinyvoice_core::pack;
use tinyvoice_core::recognition::{self, UpdateKind};
use tinyvoice_core::worker::WorkerEvent;

const TRAY_ID: &str = "tinyvoice-tray";

static ICON_IDLE: &[u8] = include_bytes!("../resources/tray_idle_dark.png");
static ICON_REC: &[u8] = include_bytes!("../resources/tray_recording_dark.png");
static ICON_TRANS: &[u8] = include_bytes!("../resources/tray_transcribing_dark.png");
static ICON_WARN: &[u8] = include_bytes!("../resources/tray_idle_warning_dark.png");

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct PartialPayload {
    committed: String,
    tentative: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct FinalPayload {
    text: String,
    language: String,
    outcome: PasteOutcome,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DownloadProgressPayload {
    id: String,
    downloaded: u64,
    total: u64,
    done: bool,
    error: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct FileProgressPayload {
    progress: f32,
    text: Option<String>,
    done: bool,
    canceled: bool,
    error: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct PillPayload {
    mode: &'static str,
    label: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct OverlayConfigPayload {
    style: OverlayStyle,
    language: String,
}

fn emit_overlay_config(app: &AppHandle, state: &AppState) {
    let (style, language, ox, oy) = state
        .settings
        .lock()
        .map(|s| {
            (
                s.overlay_style,
                s.language.clone(),
                s.overlay_x,
                s.overlay_y,
            )
        })
        .unwrap_or((OverlayStyle::MonoTitaniumPill, "en".into(), None, None));
    if let Some(win) = app.get_webview_window("status_pill") {
        let (w, h) = style.dimensions();
        let _ = win.set_size(tauri::LogicalSize::new(w, h));
        if let (Some(x), Some(y)) = (ox, oy) {
            let _ = win.set_position(tauri::PhysicalPosition::new(x, y));
        }
        if style == OverlayStyle::None {
            let _ = win.hide();
        }
    }
    let _ = app.emit(
        "tinyvoice://overlay-config",
        OverlayConfigPayload { style, language },
    );
}

fn show_pill(app: &AppHandle, state: &AppState, mode: &'static str, label: &str) {
    let (style, language, ox, oy) = state
        .settings
        .lock()
        .map(|s| {
            (
                s.overlay_style,
                s.language.clone(),
                s.overlay_x,
                s.overlay_y,
            )
        })
        .unwrap_or((OverlayStyle::MonoTitaniumPill, "en".into(), None, None));
    if style == OverlayStyle::None {
        return;
    }
    let _ = app.emit(
        "tinyvoice://overlay-config",
        OverlayConfigPayload { style, language },
    );
    let _ = app.emit(
        "tinyvoice://pill",
        PillPayload {
            mode,
            label: label.to_string(),
        },
    );
    if let Some(win) = app.get_webview_window("status_pill") {
        let (w, h) = style.dimensions();
        let _ = win.set_size(tauri::LogicalSize::new(w, h));
        if let (Some(x), Some(y)) = (ox, oy) {
            let _ = win.set_position(tauri::PhysicalPosition::new(x, y));
        } else if let Ok(Some(monitor)) = app.primary_monitor() {
            let size = monitor.size();
            let pos = monitor.position();
            let scale = monitor.scale_factor();
            let pill_w = (w * scale) as i32;
            let pill_h = (h * scale) as i32;
            let x = pos.x + (size.width as i32 - pill_w) / 2;
            let y = if style == OverlayStyle::TopEdgeRibbon {
                pos.y + (12.0 * scale) as i32
            } else {
                pos.y + size.height as i32 - pill_h - (80.0 * scale) as i32
            };
            let _ = win.set_position(tauri::PhysicalPosition::new(x, y));
        }
        let _ = win.show();
    }
}

fn hide_pill_later(app: AppHandle, state: Arc<AppState>, delay_ms: u64) {
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(delay_ms));
        let still_idle = state
            .phase
            .lock()
            .map(|p| *p == SessionPhase::Idle)
            .unwrap_or(true);
        if still_idle {
            if let Some(win) = app.get_webview_window("status_pill") {
                let _ = win.hide();
            }
        }
    });
}

fn set_tray_icon(app: &AppHandle, phase: SessionPhase, warn: bool) {
    let (bytes, tip) = match (phase, warn) {
        (SessionPhase::Listening, _) => (ICON_REC, "TinyVoice — Recording…"),
        (SessionPhase::Loading, _) => (ICON_TRANS, "TinyVoice — Loading model…"),
        (SessionPhase::Finalizing, _) => (ICON_TRANS, "TinyVoice — Processing…"),
        (SessionPhase::Idle, true) => (ICON_WARN, "TinyVoice — Model missing"),
        (SessionPhase::Idle, false) => (ICON_IDLE, "TinyVoice — Offline Voice Dictation"),
    };
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        if let Ok(img) = Image::from_bytes(bytes) {
            let _ = tray.set_icon(Some(img));
        }
        let _ = tray.set_tooltip(Some(tip));
    }
}

fn emit_status(app: &AppHandle, state: &AppState) {
    let snap = state.snapshot();
    let missing_vad = !snap.vad_installed;
    set_tray_icon(app, snap.phase, missing_vad);
    let _ = app.emit("tinyvoice://status", snap);
}

fn show_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    }
}

fn start_dictation_inner(app: &AppHandle, state: &AppState) -> Result<(), String> {
    let (pack_id, language, device_name, auto_lang, min_prob) = {
        let s = state
            .settings
            .lock()
            .map_err(|_| "settings lock poisoned")?;
        let pack = s.active_pack_id.clone().ok_or_else(|| {
            "No language pack selected. Open Models to install or pick one.".to_string()
        })?;
        (
            pack,
            s.language.clone(),
            s.input_device.clone(),
            s.auto_language,
            s.min_lid_confidence,
        )
    };

    {
        let active = state.active.lock().map_err(|_| "active lock poisoned")?;
        if active.is_some() {
            return Err("Dictation is already active.".into());
        }
    }

    let mdir = settings::models_dir();
    let effective_lang =
        if auto_lang && state.catalog.verified_asset_path("tiny-lid", &mdir).is_ok() {
            language.clone()
        } else {
            language.clone()
        };
    let _ = min_prob;

    state
        .catalog
        .verified_language_paths(&pack_id, &effective_lang, &mdir)
        .map_err(|e| format!("Model check failed: {e}"))?;

    if let Ok(mut phase) = state.phase.lock() {
        *phase = SessionPhase::Loading;
    }
    show_pill(app, state, "loading", "Loading model…");
    emit_status(app, state);

    let generation = match state
        .worker
        .start_installed(mdir, &pack_id, &effective_lang)
    {
        Ok(generation) => generation,
        Err(err) => {
            if let Ok(mut phase) = state.phase.lock() {
                *phase = SessionPhase::Idle;
            }
            show_pill(app, state, "error", "Model error");
            let st_arc = Arc::clone(app.state::<Arc<AppState>>().inner());
            hide_pill_later(app.clone(), st_arc, 1800);
            emit_status(app, state);
            return Err(format!("Could not start TinyASR worker: {err:?}"));
        }
    };

    let (tx, rx) = mpsc::sync_channel::<Vec<f32>>(64);
    let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<(), String>>(1);
    let audio_stop = Arc::new(AtomicBool::new(false));
    let capture_stop = Arc::clone(&audio_stop);
    let dev_for_thread = device_name;
    thread::Builder::new()
        .name("tinyvoice-audio-capture".into())
        .spawn(move || {
            let handle = match crate::audio::start_capture(dev_for_thread.as_deref(), tx) {
                Ok(h) => {
                    let _ = ready_tx.send(Ok(()));
                    h
                }
                Err(err) => {
                    let _ = ready_tx.send(Err(err));
                    return;
                }
            };
            while !capture_stop.load(Ordering::Relaxed) {
                thread::sleep(Duration::from_millis(25));
            }
            drop(handle);
        })
        .map_err(|e| format!("spawn audio capture: {e}"))?;

    match ready_rx.recv_timeout(Duration::from_secs(5)) {
        Ok(Ok(())) => {}
        Ok(Err(err)) => {
            audio_stop.store(true, Ordering::Relaxed);
            let _ = state.worker.cancel(generation);
            if let Ok(mut phase) = state.phase.lock() {
                *phase = SessionPhase::Idle;
            }
            show_pill(app, state, "error", "Mic error");
            let st_arc = Arc::clone(app.state::<Arc<AppState>>().inner());
            hide_pill_later(app.clone(), st_arc, 1800);
            emit_status(app, state);
            return Err(err);
        }
        Err(_) => {
            audio_stop.store(true, Ordering::Relaxed);
            let _ = state.worker.cancel(generation);
            if let Ok(mut phase) = state.phase.lock() {
                *phase = SessionPhase::Idle;
            }
            emit_status(app, state);
            return Err("Timed out opening microphone.".into());
        }
    }

    let feed_stop = Arc::clone(&audio_stop);
    let worker = Arc::clone(&state.worker);
    let app_level = app.clone();
    thread::Builder::new()
        .name("tinyvoice-audio-feed".into())
        .spawn(move || {
            let mut last_level_emit = std::time::Instant::now();
            while !feed_stop.load(Ordering::Relaxed) {
                match rx.recv_timeout(Duration::from_millis(50)) {
                    Ok(chunk) => {
                        if last_level_emit.elapsed() >= Duration::from_millis(65) {
                            let sum_sq: f32 = chunk.iter().map(|s| s * s).sum();
                            let rms = (sum_sq / chunk.len().max(1) as f32).sqrt();
                            let norm = (rms * 5.0).clamp(0.0, 1.0);
                            let _ = app_level.emit("tinyvoice://level", norm);
                            last_level_emit = std::time::Instant::now();
                        }
                        let _ = worker.feed(generation, &chunk);
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
            let _ = app_level.emit("tinyvoice://level", 0.0f32);
        })
        .map_err(|e| format!("spawn audio feeder: {e}"))?;

    if let Ok(mut active) = state.active.lock() {
        *active = Some(ActiveDictation {
            generation,
            language: effective_lang,
            cancel_requested: false,
            audio_stop,
        });
    }
    emit_status(app, state);
    Ok(())
}

fn stop_dictation_inner(app: &AppHandle, state: &AppState) -> Result<(), String> {
    let generation = {
        let mut active = state.active.lock().map_err(|_| "active lock poisoned")?;
        let Some(sess) = active.as_mut() else {
            return Ok(());
        };
        sess.audio_stop.store(true, Ordering::Relaxed);
        sess.generation
    };
    if let Ok(mut phase) = state.phase.lock() {
        *phase = SessionPhase::Finalizing;
    }
    show_pill(app, state, "processing", "Processing…");
    emit_status(app, state);
    state
        .worker
        .stop(generation)
        .map_err(|e| format!("stop worker: {e:?}"))
}

fn cancel_dictation_inner(app: &AppHandle, state: &AppState) -> Result<(), String> {
    let generation = {
        let mut active = state.active.lock().map_err(|_| "active lock poisoned")?;
        let Some(sess) = active.as_mut() else {
            return Ok(());
        };
        sess.cancel_requested = true;
        sess.audio_stop.store(true, Ordering::Relaxed);
        sess.generation
    };
    let _ = state.worker.cancel(generation);
    emit_status(app, state);
    Ok(())
}

fn toggle_dictation(app: &AppHandle) {
    let state = app.state::<Arc<AppState>>();
    let is_active = state.active.lock().map(|g| g.is_some()).unwrap_or(false);
    let result = if is_active {
        stop_dictation_inner(app, &state)
    } else {
        start_dictation_inner(app, &state)
    };
    match result {
        Ok(()) => {
            if let Ok(mut last_error) = state.action_error.lock() {
                *last_error = None;
            }
        }
        Err(err) => {
            eprintln!("TinyVoice dictation action failed: {err}");
            if let Ok(mut last_error) = state.action_error.lock() {
                *last_error = Some(err.clone());
            }
            show_main_window(app);
            let _ = app.emit("tinyvoice://notice", err);
        }
    }
    emit_status(app, &state);
}

fn spawn_event_forwarder(app: AppHandle, state: Arc<AppState>) {
    let _ = thread::Builder::new()
        .name("tinyvoice-events".into())
        .spawn(move || {
            loop {
                let Some(event) = state.worker.recv_event_timeout(Duration::from_millis(250))
                else {
                    continue;
                };
                match event {
                    WorkerEvent::Loading { .. } => {
                        if let Ok(mut p) = state.phase.lock() {
                            *p = SessionPhase::Loading;
                        }
                        show_pill(&app, &state, "loading", "Loading model…");
                        emit_status(&app, &state);
                    }
                    WorkerEvent::Listening { .. } => {
                        if let Ok(mut p) = state.phase.lock() {
                            *p = SessionPhase::Listening;
                        }
                        show_pill(&app, &state, "recording", "Recording");
                        emit_status(&app, &state);
                    }
                    WorkerEvent::Text {
                        kind,
                        committed,
                        tentative,
                        ..
                    } => {
                        let is_canceled = state
                            .active
                            .lock()
                            .ok()
                            .and_then(|g| g.as_ref().map(|a| a.cancel_requested))
                            .unwrap_or(true);
                        if !is_canceled
                            && matches!(
                                kind,
                                UpdateKind::Partial | UpdateKind::Commit | UpdateKind::Replace
                            )
                        {
                            let _ = app.emit(
                                "tinyvoice://partial",
                                PartialPayload {
                                    committed,
                                    tentative,
                                },
                            );
                        }
                    }
                    WorkerEvent::Final { text, .. } => {
                        let (canceled, lang) = if let Ok(mut active) = state.active.lock() {
                            if let Some(sess) = active.take() {
                                sess.audio_stop.store(true, Ordering::Relaxed);
                                (sess.cancel_requested, sess.language)
                            } else {
                                (true, String::new())
                            }
                        } else {
                            (true, String::new())
                        };
                        if let Ok(mut p) = state.phase.lock() {
                            *p = SessionPhase::Idle;
                        }
                        emit_status(&app, &state);
                        if !canceled {
                            let (paste_method, restore_cb, history_on) = state
                                .settings
                                .lock()
                                .map(|s| (s.paste_method, s.restore_clipboard, s.history_enabled))
                                .unwrap_or_default();
                            let app_clone = app.clone();
                            let state_clone = Arc::clone(&state);
                            let final_text = text.clone();
                            let final_lang = lang.clone();
                            thread::spawn(move || {
                                let outcome =
                                    paste::insert_final_text(&final_text, paste_method, restore_cb);
                                let _ = history::append_history(
                                    history_on,
                                    &final_lang,
                                    "dictation",
                                    &final_text,
                                );
                                let done_label = if outcome.inserted {
                                    "Inserted"
                                } else if outcome.copied_to_clipboard {
                                    "Copied"
                                } else {
                                    "No speech"
                                };
                                show_pill(&app_clone, &state_clone, "done", done_label);
                                hide_pill_later(app_clone.clone(), state_clone, 1300);
                                let _ = app_clone.emit(
                                    "tinyvoice://final",
                                    FinalPayload {
                                        text: final_text,
                                        language: final_lang,
                                        outcome,
                                    },
                                );
                            });
                        }
                    }
                    WorkerEvent::Canceled { .. } => {
                        if let Ok(mut active) = state.active.lock() {
                            if let Some(sess) = active.take() {
                                sess.audio_stop.store(true, Ordering::Relaxed);
                            }
                        }
                        if let Ok(mut p) = state.phase.lock() {
                            *p = SessionPhase::Idle;
                        }
                        show_pill(&app, &state, "canceled", "Canceled");
                        hide_pill_later(app.clone(), Arc::clone(&state), 900);
                        let _ = app.emit(
                            "tinyvoice://partial",
                            PartialPayload {
                                committed: String::new(),
                                tentative: String::new(),
                            },
                        );
                        emit_status(&app, &state);
                    }
                    WorkerEvent::Error { message, .. } => {
                        if let Ok(mut active) = state.active.lock() {
                            if let Some(sess) = active.take() {
                                sess.audio_stop.store(true, Ordering::Relaxed);
                            }
                        }
                        if let Ok(mut p) = state.phase.lock() {
                            *p = SessionPhase::Idle;
                        }
                        show_pill(&app, &state, "error", "Error");
                        hide_pill_later(app.clone(), Arc::clone(&state), 1800);
                        let _ = app.emit("tinyvoice://notice", message);
                        emit_status(&app, &state);
                    }
                    WorkerEvent::Unloaded => {
                        emit_status(&app, &state);
                    }
                }
            }
        });
}

fn normalize_shortcut(shortcut_str: &str) -> String {
    shortcut_str
        .split('+')
        .map(|part| match part.trim().to_ascii_lowercase().as_str() {
            "meta" | "win" | "windows" | "os" => "Super".to_string(),
            "control" => "Ctrl".to_string(),
            _ => part.trim().to_string(),
        })
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("+")
}

fn register_shortcut(app: &AppHandle, shortcut_str: &str) -> Result<(), String> {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    let normalized = normalize_shortcut(shortcut_str);
    // On KDE Plasma Wayland, register directly with kglobalaccel so Meta/Super combos work
    // globally across every app with zero manual System Settings steps.
    if kde_shortcut::is_kde_plasma() {
        return kde_shortcut::sync_shortcut(&normalized).map(|_| ());
    }
    if normalized.is_empty() {
        return Ok(());
    }
    gs.on_shortcut(normalized.as_str(), |app, _shortcut, event| {
        if event.state() == ShortcutState::Pressed {
            toggle_dictation(app);
        }
    })
    .map_err(|e| format!("register shortcut '{normalized}': {e}"))
}

fn record_shortcut_state(state: &AppState, active: bool, error: Option<String>) {
    if let Ok(mut registered) = state.shortcut_active.lock() {
        *registered = active;
    }
    if let Ok(mut last_error) = state.shortcut_error.lock() {
        *last_error = error;
    }
}

#[tauri::command]
fn install_wayland_toggle_entry() -> Result<String, String> {
    kde_shortcut::write_toggle_entry()
}

#[tauri::command]
fn get_overlay_config(state: State<'_, Arc<AppState>>) -> OverlayConfigPayload {
    state
        .settings
        .lock()
        .map(|s| OverlayConfigPayload {
            style: s.overlay_style,
            language: s.language.clone(),
        })
        .unwrap_or(OverlayConfigPayload {
            style: OverlayStyle::MonoTitaniumPill,
            language: "en".into(),
        })
}

#[tauri::command]
fn save_overlay_position(state: State<'_, Arc<AppState>>, x: i32, y: i32) -> Result<(), String> {
    let mut guard = state
        .settings
        .lock()
        .map_err(|_| "settings lock poisoned")?;
    guard.overlay_x = Some(x);
    guard.overlay_y = Some(y);
    settings::save_settings(&guard)
}

#[tauri::command]
fn preview_overlay(app: AppHandle, state: State<'_, Arc<AppState>>) {
    show_pill(&app, &state, "recording", "Recording");
    let _ = app.emit(
        "tinyvoice://partial",
        PartialPayload {
            committed: "Drag to position — ".into(),
            tentative: "live text appears here…".into(),
        },
    );
    let _ = app.emit("tinyvoice://level", 0.65f32);
    let app_clone = app.clone();
    let st_arc = Arc::clone(state.inner());
    hide_pill_later(app_clone, st_arc, 6000);
}

#[tauri::command]
fn enable_wayland_autopaste() -> Result<(), String> {
    wayland_paste::connect_portal()
}

// ---------------------------------------------------------------------------
// IPC Commands
// ---------------------------------------------------------------------------

#[tauri::command]
fn set_shortcut_paused(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    paused: bool,
) -> Result<(), String> {
    let shortcut = state
        .settings
        .lock()
        .map(|s| s.shortcut.clone())
        .unwrap_or_default();
    let result = if kde_shortcut::is_kde_plasma() {
        kde_shortcut::set_paused(paused, &shortcut).map(|_| ())
    } else if paused {
        let _ = app.global_shortcut().unregister_all();
        Ok(())
    } else {
        register_shortcut(&app, &shortcut)
    };
    match &result {
        Ok(()) => record_shortcut_state(&state, !paused && !shortcut.trim().is_empty(), None),
        Err(err) => record_shortcut_state(&state, false, Some(err.clone())),
    }
    emit_status(&app, &state);
    result
}

#[tauri::command]
fn get_status(state: State<'_, Arc<AppState>>) -> StatusSnapshot {
    state.snapshot()
}

#[tauri::command]
fn get_settings(state: State<'_, Arc<AppState>>) -> AppSettings {
    state.settings.lock().map(|g| g.clone()).unwrap_or_default()
}

#[tauri::command]
fn update_settings(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    mut next: AppSettings,
) -> Result<AppSettings, String> {
    next.idle_unload_secs = next.idle_unload_secs.clamp(30, 3600);
    next.threads = next.threads.clamp(1, 16);
    next.min_lid_confidence = next.min_lid_confidence.clamp(0.1, 0.99);
    let prev_shortcut = state
        .settings
        .lock()
        .map(|s| s.shortcut.clone())
        .unwrap_or_default();
    if next.shortcut != prev_shortcut {
        if let Err(err) = register_shortcut(&app, &next.shortcut) {
            let restored = register_shortcut(&app, &prev_shortcut).is_ok();
            record_shortcut_state(
                &state,
                restored && !prev_shortcut.trim().is_empty(),
                Some(err.clone()),
            );
            emit_status(&app, &state);
            return Err(err);
        }
        record_shortcut_state(&state, !next.shortcut.trim().is_empty(), None);
    }
    if next.autostart {
        let _ = app.autolaunch().enable();
    } else {
        let _ = app.autolaunch().disable();
    }
    state
        .worker
        .set_idle_timeout(Some(Duration::from_secs(next.idle_unload_secs)));
    settings::save_settings(&next)?;
    if let Ok(mut guard) = state.settings.lock() {
        *guard = next.clone();
    }
    emit_overlay_config(&app, &state);
    emit_status(&app, &state);
    Ok(next)
}

#[tauri::command]
fn list_devices() -> Vec<String> {
    crate::audio::list_input_devices()
}

#[tauri::command]
fn start_dictation(app: AppHandle, state: State<'_, Arc<AppState>>) -> Result<(), String> {
    start_dictation_inner(&app, &state)
}

#[tauri::command]
fn stop_dictation(app: AppHandle, state: State<'_, Arc<AppState>>) -> Result<(), String> {
    stop_dictation_inner(&app, &state)
}

#[tauri::command]
fn cancel_dictation(app: AppHandle, state: State<'_, Arc<AppState>>) -> Result<(), String> {
    cancel_dictation_inner(&app, &state)
}

#[tauri::command]
fn unload_worker(app: AppHandle, state: State<'_, Arc<AppState>>) -> Result<(), String> {
    state
        .worker
        .unload_now()
        .map_err(|e| format!("unload worker: {e:?}"))?;
    emit_status(&app, &state);
    Ok(())
}

#[tauri::command]
fn list_catalog(state: State<'_, Arc<AppState>>) -> Vec<CatalogItemView> {
    state.catalog_view()
}

#[tauri::command]
fn download_asset(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<(), String> {
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut map = state
            .download_cancels
            .lock()
            .map_err(|_| "download lock poisoned")?;
        if map.contains_key(&id) {
            return Err("Download already in progress.".into());
        }
        map.insert(id.clone(), Arc::clone(&cancel));
    }
    let st = Arc::clone(&state);
    thread::spawn(move || {
        let mdir = settings::models_dir();
        let entry = st.catalog.find_entry(&id);
        let total_hint = entry.as_ref().map(|e| e.bytes).unwrap_or(0);
        let app_prog = app.clone();
        let id_prog = id.clone();
        let res =
            download::download_official(&st.catalog, &id, &mdir, &cancel, move |done, total| {
                let _ = app_prog.emit(
                    "tinyvoice://download-progress",
                    DownloadProgressPayload {
                        id: id_prog.clone(),
                        downloaded: done,
                        total: if total > 0 { total } else { total_hint },
                        done: false,
                        error: None,
                    },
                );
            });
        let outcome = match res {
            Ok(compressed_path) => {
                // Install & verify into uncompressed runtime file + atomic receipt.
                let install_res = if let Some(asset) = st
                    .catalog
                    .required_assets
                    .iter()
                    .chain(st.catalog.optional_assets.iter())
                    .find(|a| a.id == id)
                {
                    pack::install_asset(&compressed_path, &mdir, asset, &st.catalog.model_revision)
                } else if let Some(p) = st.catalog.packs.iter().find(|p| p.id == id) {
                    pack::install_pack(&compressed_path, &mdir, p, &st.catalog.model_revision)
                } else {
                    Err(pack::InstallError::InvalidName)
                };
                match install_res {
                    Ok(_) => {
                        let _ = std::fs::remove_file(&compressed_path);
                        Ok(())
                    }
                    Err(e) => Err(e.to_string()),
                }
            }
            Err(e) => Err(e.to_string()),
        };
        if let Ok(mut map) = st.download_cancels.lock() {
            map.remove(&id);
        }
        let _ = app.emit(
            "tinyvoice://download-progress",
            DownloadProgressPayload {
                id,
                downloaded: total_hint,
                total: total_hint,
                done: true,
                error: outcome.err(),
            },
        );
        emit_status(&app, &st);
    });
    Ok(())
}

#[tauri::command]
fn cancel_download(state: State<'_, Arc<AppState>>, id: String) {
    if let Ok(map) = state.download_cancels.lock() {
        if let Some(flag) = map.get(&id) {
            flag.store(true, Ordering::Relaxed);
        }
    }
}

#[tauri::command]
fn delete_asset(app: AppHandle, state: State<'_, Arc<AppState>>, id: String) -> Result<(), String> {
    let mdir = settings::models_dir();
    let entry = state
        .catalog
        .find_entry(&id)
        .ok_or_else(|| "Unknown asset.".to_string())?;
    let unpacked = entry.filename.strip_suffix(".gz").unwrap_or(entry.filename);
    let target = mdir.join(unpacked);
    let receipt = pack::receipt_path(&target);
    if target.exists() {
        std::fs::remove_file(&target).map_err(|e| format!("remove {}: {e}", target.display()))?;
    }
    if receipt.exists() {
        let _ = std::fs::remove_file(&receipt);
    }
    emit_status(&app, &state);
    Ok(())
}

#[tauri::command]
fn import_local_file(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
    source_path: String,
) -> Result<(), String> {
    let mdir = settings::models_dir();
    let src = Path::new(&source_path);
    if let Some(asset) = state
        .catalog
        .required_assets
        .iter()
        .chain(state.catalog.optional_assets.iter())
        .find(|a| a.id == id)
    {
        pack::install_asset(src, &mdir, asset, &state.catalog.model_revision)
            .map_err(|e| e.to_string())?;
    } else if let Some(p) = state.catalog.packs.iter().find(|p| p.id == id) {
        pack::install_pack(src, &mdir, p, &state.catalog.model_revision)
            .map_err(|e| e.to_string())?;
    } else {
        return Err(format!("Unknown TinyASR asset: {id}"));
    }
    emit_status(&app, &state);
    Ok(())
}

#[tauri::command]
fn transcribe_file(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    path: String,
) -> Result<(), String> {
    let (pack_id, language, auto_lang, min_prob, history_on) = {
        let s = state
            .settings
            .lock()
            .map_err(|_| "settings lock poisoned")?;
        let pack = s
            .active_pack_id
            .clone()
            .ok_or_else(|| "Select a language pack first.".to_string())?;
        (
            pack,
            s.language.clone(),
            s.auto_language,
            s.min_lid_confidence,
            s.history_enabled,
        )
    };
    let mdir = settings::models_dir();
    let (model, vad) = state
        .catalog
        .verified_language_paths(&pack_id, &language, &mdir)
        .map_err(|e| format!("Model verification failed: {e}"))?;

    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut fc = state.file_cancel.lock().map_err(|_| "file lock poisoned")?;
        *fc = Some(Arc::clone(&cancel));
    }

    let st = Arc::clone(&state);
    thread::spawn(move || {
        let pcm = match crate::audio::load_wav_16k_mono(Path::new(&path)) {
            Ok(p) => p,
            Err(err) => {
                let _ = app.emit(
                    "tinyvoice://file-progress",
                    FileProgressPayload {
                        progress: 0.0,
                        text: None,
                        done: true,
                        canceled: false,
                        error: Some(err),
                    },
                );
                return;
            }
        };
        let mut resolved_lang = language.clone();
        let mut resolved_model = model;
        if auto_lang && st.catalog.verified_asset_path("tiny-lid", &mdir).is_ok() {
            let probe_len = pcm.len().min(30 * 16_000);
            if probe_len > 0 {
                if let Ok(Some((detected, _conf))) = recognition::detect_installed_language(
                    &st.catalog,
                    &mdir,
                    &pcm[..probe_len],
                    min_prob,
                ) {
                    if let Some(p) = st.catalog.packs.iter().find(|p| {
                        p.languages
                            .iter()
                            .any(|l| l.eq_ignore_ascii_case(&detected))
                    }) {
                        if let Ok((dm, _)) =
                            st.catalog.verified_language_paths(&p.id, &detected, &mdir)
                        {
                            resolved_lang = detected;
                            resolved_model = dm;
                        }
                    }
                }
            }
        }
        let total = pcm.len();
        let app_p = app.clone();
        let chunks: Vec<Vec<f32>> = pcm.chunks(16_000).map(Vec::from).collect();
        let res = recognition::decode_file_with_progress(
            &resolved_model,
            &vad,
            &resolved_lang,
            chunks,
            total,
            Some(&cancel),
            |progress| {
                let _ = app_p.emit(
                    "tinyvoice://file-progress",
                    FileProgressPayload {
                        progress,
                        text: None,
                        done: false,
                        canceled: false,
                        error: None,
                    },
                );
            },
        );
        if let Ok(mut fc) = st.file_cancel.lock() {
            *fc = None;
        }
        match res {
            Ok(text) => {
                let _ = history::append_history(history_on, &resolved_lang, "file", &text);
                let _ = app.emit(
                    "tinyvoice://file-progress",
                    FileProgressPayload {
                        progress: 1.0,
                        text: Some(text),
                        done: true,
                        canceled: false,
                        error: None,
                    },
                );
            }
            Err(recognition::DecodeError::Canceled) => {
                let _ = app.emit(
                    "tinyvoice://file-progress",
                    FileProgressPayload {
                        progress: 0.0,
                        text: None,
                        done: true,
                        canceled: true,
                        error: None,
                    },
                );
            }
            Err(err) => {
                let _ = app.emit(
                    "tinyvoice://file-progress",
                    FileProgressPayload {
                        progress: 0.0,
                        text: None,
                        done: true,
                        canceled: false,
                        error: Some(err.to_string()),
                    },
                );
            }
        }
    });
    Ok(())
}

#[tauri::command]
fn cancel_file_job(state: State<'_, Arc<AppState>>) {
    if let Ok(fc) = state.file_cancel.lock() {
        if let Some(flag) = fc.as_ref() {
            flag.store(true, Ordering::Relaxed);
        }
    }
}

#[tauri::command]
fn list_history(state: State<'_, Arc<AppState>>) -> Vec<HistoryEntry> {
    let on = state
        .settings
        .lock()
        .map(|s| s.history_enabled)
        .unwrap_or(false);
    if !on {
        return Vec::new();
    }
    history::load_history()
}

#[tauri::command]
fn clear_history() -> Result<(), String> {
    history::clear_history()
}

#[tauri::command]
fn copy_text(text: String) -> Result<(), String> {
    paste::write_clipboard(&text)
}

#[tauri::command]
fn probe_paste_tools() -> PasteToolReport {
    paste::probe_paste_tools()
}

#[tauri::command]
fn open_models_dir() -> Result<(), String> {
    let dir = settings::models_dir();
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::process::Command::new("xdg-open").arg(&dir).spawn();
    Ok(())
}

pub fn run() {
    let state = match AppState::new() {
        Ok(s) => Arc::new(s),
        Err(err) => {
            eprintln!("Failed to initialize TinyVoice: {err}");
            std::process::exit(1);
        }
    };

    let state_for_setup = Arc::clone(&state);

    tauri::Builder::default()
        .manage(state)
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if args.iter().any(|a| a == "--toggle-dictation") {
                toggle_dictation(app);
            } else if args.iter().any(|a| a == "--cancel-dictation") {
                let st = app.state::<Arc<AppState>>();
                let _ = cancel_dictation_inner(app, &st);
            } else {
                show_main_window(app);
            }
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(move |app| {
            let handle = app.handle().clone();

            let open_item =
                MenuItem::with_id(&handle, "open", "Open TinyVoice", true, None::<&str>)?;
            let toggle_item = MenuItem::with_id(
                &handle,
                "toggle",
                "Start / Stop Dictation",
                true,
                None::<&str>,
            )?;
            let cancel_item =
                MenuItem::with_id(&handle, "cancel", "Cancel Dictation", true, None::<&str>)?;
            let quit_item =
                MenuItem::with_id(&handle, "quit", "Quit TinyVoice", true, None::<&str>)?;
            let menu = Menu::with_items(
                &handle,
                &[&open_item, &toggle_item, &cancel_item, &quit_item],
            )?;

            let init_bytes = if state_for_setup.snapshot().vad_installed {
                ICON_IDLE
            } else {
                ICON_WARN
            };
            let tray_img = Image::from_bytes(init_bytes)?;
            let _tray = TrayIconBuilder::with_id(TRAY_ID)
                .icon(tray_img)
                .tooltip("TinyVoice — Offline Voice Dictation")
                .menu(&menu)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "open" => show_main_window(app),
                    "toggle" => toggle_dictation(app),
                    "cancel" => {
                        let st = app.state::<Arc<AppState>>();
                        let _ = cancel_dictation_inner(app, &st);
                    }
                    "quit" => {
                        let st = app.state::<Arc<AppState>>();
                        let _ = st.worker.unload_now();
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_main_window(tray.app_handle());
                    }
                })
                .build(&handle)?;

            let shortcut = state_for_setup
                .settings
                .lock()
                .map(|s| s.shortcut.clone())
                .unwrap_or_default();
            match register_shortcut(&handle, &shortcut) {
                Ok(()) => {
                    record_shortcut_state(&state_for_setup, !shortcut.trim().is_empty(), None)
                }
                Err(err) => {
                    eprintln!("TinyVoice shortcut unavailable: {err}");
                    record_shortcut_state(&state_for_setup, false, Some(err.clone()));
                    let _ = handle.emit("tinyvoice://notice", err);
                }
            }

            spawn_event_forwarder(handle.clone(), Arc::clone(&state_for_setup));
            // Silently restore Wayland RemoteDesktop auto-paste session if user previously approved it.
            if wayland_paste::has_saved_token() {
                thread::spawn(|| {
                    let _ = wayland_paste::connect_portal();
                });
            }
            if std::env::args().any(|a| a == "--toggle-dictation") {
                let app_toggle = handle.clone();
                thread::spawn(move || {
                    thread::sleep(Duration::from_millis(250));
                    toggle_dictation(&app_toggle);
                });
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            // Keep app running in system tray when user closes the window.
            if let WindowEvent::CloseRequested { api, .. } = event {
                let _ = window.hide();
                api.prevent_close();
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_status,
            get_settings,
            update_settings,
            list_devices,
            start_dictation,
            stop_dictation,
            cancel_dictation,
            unload_worker,
            list_catalog,
            download_asset,
            cancel_download,
            delete_asset,
            import_local_file,
            transcribe_file,
            cancel_file_job,
            list_history,
            clear_history,
            copy_text,
            probe_paste_tools,
            open_models_dir,
            set_shortcut_paused,
            install_wayland_toggle_entry,
            enable_wayland_autopaste,
            get_overlay_config,
            save_overlay_position,
            preview_overlay,
        ])
        .run(tauri::generate_context!())
        .expect("error running TinyVoice desktop application");
}
