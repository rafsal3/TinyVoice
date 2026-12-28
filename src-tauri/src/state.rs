use crate::live_typer::LiveTyper;
use crate::settings::{self, AppSettings};
use serde::Serialize;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tinyvoice_core::catalog::Catalog;
use tinyvoice_core::process_worker::{ProcessWorker, ProcessWorkerConfig};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionPhase {
    Idle,
    Loading,
    Listening,
    Finalizing,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogItemView {
    pub id: String,
    pub kind: String, // "required" | "optional" | "pack"
    pub display_name: String,
    pub filename: String,
    pub languages: Vec<String>,
    pub bytes: u64,
    pub installed: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusSnapshot {
    pub phase: SessionPhase,
    pub worker_alive: bool,
    pub worker_pid: Option<u32>,
    pub installed_languages: Vec<String>,
    pub vad_installed: bool,
    pub lid_installed: bool,
    pub active_pack_id: Option<String>,
    pub active_language: String,
    pub models_dir: String,
    pub shortcut_error: Option<String>,
    pub shortcut_active: bool,
    pub action_error: Option<String>,
}

pub struct ActiveDictation {
    pub generation: u64,
    pub language: String,
    pub cancel_requested: bool,
    pub audio_stop: Arc<AtomicBool>,
    pub live_typer_gen: Option<u64>,
}

pub struct AppState {
    pub catalog: Catalog,
    pub settings: Mutex<AppSettings>,
    pub worker: Arc<ProcessWorker>,
    pub phase: Mutex<SessionPhase>,
    pub active: Mutex<Option<ActiveDictation>>,
    pub live_typer: Mutex<LiveTyper>,
    pub pill_generation: AtomicU64,
    pub overlay_size: Mutex<(f64, f64)>,
    pub download_cancels: Mutex<HashMap<String, Arc<AtomicBool>>>,
    pub file_cancel: Mutex<Option<Arc<AtomicBool>>>,
    pub shortcut_error: Mutex<Option<String>>,
    pub shortcut_active: Mutex<bool>,
    pub action_error: Mutex<Option<String>>,
}

impl AppState {
    pub fn new() -> Result<Self, String> {
        let catalog = Catalog::official()?;
        let mut settings = settings::load_settings();
        let mdir = settings::models_dir();
        let _ = std::fs::create_dir_all(&mdir);

        // If user has no active pack saved yet, auto-select the first verified installed pack.
        if settings.active_pack_id.is_none() {
            if let Some(first) = catalog
                .packs
                .iter()
                .find(|p| catalog.verified_pack_path(&p.id, &mdir).is_ok())
            {
                settings.active_pack_id = Some(first.id.clone());
                if !first.languages.iter().any(|l| l == &settings.language) {
                    if let Some(lang) = first.languages.first() {
                        settings.language = lang.clone();
                    }
                }
            }
        }

        let exe = std::env::current_exe().map_err(|e| format!("current_exe: {e}"))?;
        let worker_cfg = ProcessWorkerConfig {
            executable: exe,
            args: vec!["--tinyvoice-worker".into()],
            idle_timeout: Some(Duration::from_secs(settings.idle_unload_secs)),
            threads: settings.threads,
        };
        let worker = Arc::new(ProcessWorker::new(worker_cfg));

        let initial_overlay_size = settings.overlay_style.dimensions();
        Ok(Self {
            catalog,
            settings: Mutex::new(settings),
            worker,
            phase: Mutex::new(SessionPhase::Idle),
            active: Mutex::new(None),
            live_typer: Mutex::new(LiveTyper::new()),
            pill_generation: AtomicU64::new(0),
            overlay_size: Mutex::new(initial_overlay_size),
            download_cancels: Mutex::new(HashMap::new()),
            file_cancel: Mutex::new(None),
            shortcut_error: Mutex::new(None),
            shortcut_active: Mutex::new(false),
            action_error: Mutex::new(None),
        })
    }

    pub fn snapshot(&self) -> StatusSnapshot {
        let mdir = settings::models_dir();
        let settings = self.settings.lock().map(|g| g.clone()).unwrap_or_default();
        let phase = self.phase.lock().map(|g| *g).unwrap_or(SessionPhase::Idle);
        let pid = self.worker.worker_pid();
        StatusSnapshot {
            phase,
            worker_alive: pid.is_some(),
            worker_pid: pid,
            installed_languages: self.catalog.installed_languages(&mdir),
            vad_installed: self
                .catalog
                .verified_asset_path("silero-vad", &mdir)
                .is_ok(),
            lid_installed: self.catalog.verified_asset_path("tiny-lid", &mdir).is_ok(),
            active_pack_id: settings.active_pack_id,
            active_language: settings.language,
            models_dir: mdir.to_string_lossy().into_owned(),
            shortcut_error: self
                .shortcut_error
                .lock()
                .ok()
                .and_then(|error| error.clone()),
            shortcut_active: self
                .shortcut_active
                .lock()
                .map(|active| *active)
                .unwrap_or(false),
            action_error: self
                .action_error
                .lock()
                .ok()
                .and_then(|error| error.clone()),
        }
    }

    pub fn catalog_view(&self) -> Vec<CatalogItemView> {
        let mdir = settings::models_dir();
        let mut out = Vec::new();
        for asset in &self.catalog.required_assets {
            out.push(CatalogItemView {
                id: asset.id.clone(),
                kind: "required".into(),
                display_name: asset.id.clone(),
                filename: asset.filename.clone(),
                languages: Vec::new(),
                bytes: asset.bytes,
                installed: self.catalog.verified_asset_path(&asset.id, &mdir).is_ok(),
            });
        }
        for asset in &self.catalog.optional_assets {
            out.push(CatalogItemView {
                id: asset.id.clone(),
                kind: "optional".into(),
                display_name: asset.id.clone(),
                filename: asset.filename.clone(),
                languages: Vec::new(),
                bytes: asset.bytes,
                installed: self.catalog.verified_asset_path(&asset.id, &mdir).is_ok(),
            });
        }
        for pack in &self.catalog.packs {
            out.push(CatalogItemView {
                id: pack.id.clone(),
                kind: "pack".into(),
                display_name: pack.display_name.clone().unwrap_or_else(|| pack.id.clone()),
                filename: pack.filename.clone(),
                languages: pack.languages.clone(),
                bytes: pack.bytes,
                installed: self.catalog.verified_pack_path(&pack.id, &mdir).is_ok(),
            });
        }
        out
    }
}
