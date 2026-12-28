use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

pub const APP_ID: &str = "dev.shadCT.tinyvoice";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PasteMethod {
    ShiftInsert,
    CtrlV,
    CtrlShiftV,
    CopyOnly,
}

impl Default for PasteMethod {
    fn default() -> Self {
        #[cfg(target_os = "linux")]
        {
            Self::ShiftInsert
        }
        #[cfg(not(target_os = "linux"))]
        {
            Self::CtrlV
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OverlayStyle {
    None,
    #[serde(alias = "pill")]
    MonoTitaniumPill,
    FrostedGlassPill,
    LiveBarsCapsule,
    PorcelainLight,
    TitaniumOrb,
    RadarRipple,
    MicroCornerChip,
    ProgressRingDial,
    DynamicIsland,
    IslandLiveText,
    TopEdgeRibbon,
    FloatingDockBar,
    LiveSubtitleCard,
    GlassSpeechBubble,
    SplitActionCard,
    TerminalBox,
    BraunHardware,
    AuroraGlowBar,
    VerticalSideRail,
    DualToneSplitPill,
}

impl Default for OverlayStyle {
    fn default() -> Self {
        Self::MonoTitaniumPill
    }
}

impl OverlayStyle {
    pub fn dimensions(self) -> (f64, f64) {
        match self {
            Self::None => (1.0, 1.0),
            Self::MonoTitaniumPill | Self::FrostedGlassPill | Self::PorcelainLight => (248.0, 68.0),
            Self::LiveBarsCapsule => (240.0, 68.0),
            Self::TitaniumOrb => (112.0, 112.0),
            Self::RadarRipple => (120.0, 132.0),
            Self::MicroCornerChip => (168.0, 54.0),
            Self::ProgressRingDial => (108.0, 108.0),
            Self::DynamicIsland | Self::DualToneSplitPill => (254.0, 68.0),
            Self::IslandLiveText => (380.0, 86.0),
            Self::TopEdgeRibbon => (410.0, 56.0),
            Self::FloatingDockBar => (320.0, 72.0),
            Self::LiveSubtitleCard => (380.0, 116.0),
            Self::GlassSpeechBubble => (368.0, 122.0),
            Self::SplitActionCard => (376.0, 114.0),
            Self::TerminalBox => (376.0, 100.0),
            Self::BraunHardware => (256.0, 70.0),
            Self::AuroraGlowBar => (288.0, 72.0),
            Self::VerticalSideRail => (82.0, 214.0),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    pub active_pack_id: Option<String>,
    pub language: String,
    pub auto_language: bool,
    pub min_lid_confidence: f32,
    pub history_enabled: bool,
    pub paste_method: PasteMethod,
    pub restore_clipboard: bool,
    pub overlay_style: OverlayStyle,
    pub overlay_x: Option<i32>,
    pub overlay_y: Option<i32>,
    pub idle_unload_secs: u64,
    pub threads: usize,
    pub shortcut: String,
    pub autostart: bool,
    pub input_device: Option<String>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            active_pack_id: None,
            language: "en".into(),
            auto_language: false,
            min_lid_confidence: 0.60,
            history_enabled: false,
            paste_method: PasteMethod::default(),
            restore_clipboard: true,
            overlay_style: OverlayStyle::MonoTitaniumPill,
            overlay_x: None,
            overlay_y: None,
            idle_unload_secs: 60,
            threads: 4,
            shortcut: "Alt+Space".into(),
            autostart: false,
            input_device: None,
        }
    }
}

pub fn config_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(APP_ID)
}

pub fn data_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(APP_ID)
}

pub fn models_dir() -> PathBuf {
    data_dir().join("models")
}

pub fn settings_path() -> PathBuf {
    config_dir().join("settings.json")
}

pub fn load_settings() -> AppSettings {
    let path = settings_path();
    let Ok(raw) = fs::read_to_string(&path) else {
        return AppSettings::default();
    };
    let mut settings: AppSettings = serde_json::from_str(&raw).unwrap_or_default();
    settings.idle_unload_secs = settings.idle_unload_secs.clamp(30, 3600);
    settings.threads = settings.threads.clamp(1, 16);
    settings.min_lid_confidence = settings.min_lid_confidence.clamp(0.1, 0.99);
    settings
}

pub fn save_settings(settings: &AppSettings) -> Result<(), String> {
    write_json_atomic(&settings_path(), settings)
}

pub fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create dir {}: {e}", parent.display()))?;
    }
    let tmp = path.with_extension("json.tmp");
    let data = serde_json::to_vec_pretty(value).map_err(|e| format!("serialize json: {e}"))?;
    {
        let mut file = File::create(&tmp).map_err(|e| format!("create temp file: {e}"))?;
        file.write_all(&data)
            .map_err(|e| format!("write temp file: {e}"))?;
        file.sync_all()
            .map_err(|e| format!("sync temp file: {e}"))?;
    }
    fs::rename(&tmp, path).map_err(|e| format!("rename {}: {e}", path.display()))
}
