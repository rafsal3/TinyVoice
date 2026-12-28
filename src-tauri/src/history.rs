use crate::settings::{data_dir, write_json_atomic};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_ENTRIES: usize = 500;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub id: u64,
    pub timestamp_ms: u64,
    pub language: String,
    pub source: String,
    pub text: String,
}

fn history_path() -> PathBuf {
    data_dir().join("history.json")
}

pub fn load_history() -> Vec<HistoryEntry> {
    let Ok(raw) = fs::read_to_string(history_path()) else {
        return Vec::new();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn append_history(enabled: bool, language: &str, source: &str, text: &str) -> Result<(), String> {
    if !enabled || text.trim().is_empty() {
        return Ok(());
    }
    let mut entries = load_history();
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let next_id = entries.first().map(|e| e.id + 1).unwrap_or(1);
    entries.insert(
        0,
        HistoryEntry {
            id: next_id,
            timestamp_ms: now_ms,
            language: language.to_string(),
            source: source.to_string(),
            text: text.to_string(),
        },
    );
    entries.truncate(MAX_ENTRIES);
    write_json_atomic(&history_path(), &entries)
}

pub fn clear_history() -> Result<(), String> {
    let path = history_path();
    if path.exists() {
        fs::remove_file(&path).map_err(|e| format!("remove history: {e}"))?;
    }
    Ok(())
}
