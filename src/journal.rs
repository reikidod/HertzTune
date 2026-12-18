use crate::persistence::{self, StoreError};
use chrono::{SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::PathBuf,
    sync::{Mutex, OnceLock},
};

const MAX_JOURNAL_BYTES: u64 = 4 * 1024 * 1024;
static TEMP_SEQUENCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

pub(crate) fn next_temp_id() -> u64 {
    TEMP_SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}
static JOURNAL_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct HistoryEntry {
    pub operation_id: String,
    pub operation_type: String,
    pub action: String,
    pub tweak_id: String,
    pub display_name: String,
    pub detail: String,
    pub result: String,
    pub error_code: Option<String>,
    pub old_value: Option<String>,
    pub new_value: Option<String>,
    pub timestamp: String,
}

impl Default for HistoryEntry {
    fn default() -> Self {
        Self {
            operation_id: String::new(),
            operation_type: String::new(),
            action: String::new(),
            tweak_id: String::new(),
            display_name: String::new(),
            detail: String::new(),
            result: "legacy".into(),
            error_code: None,
            old_value: None,
            new_value: None,
            timestamp: String::new(),
        }
    }
}

impl HistoryEntry {
    pub fn new(action: &str, tweak_id: &str, display_name: &str, detail: &str) -> Self {
        let now = Utc::now();
        static NEXT_ID: std::sync::atomic::AtomicU64 =
            std::sync::atomic::AtomicU64::new(1);
        let operation_id = format!(
            "{}-{}-{}",
            now.timestamp_millis(),
            std::process::id(),
            NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        );
        Self {
            operation_id,
            operation_type: action.into(),
            action: action.into(),
            tweak_id: tweak_id.into(),
            display_name: display_name.into(),
            detail: detail.into(),
            result: "success".into(),
            error_code: None,
            old_value: None,
            new_value: None,
            timestamp: now.to_rfc3339_opts(SecondsFormat::Millis, true),
        }
    }

    pub fn with_values(mut self, old_value: Option<String>, new_value: Option<String>) -> Self {
        self.old_value = old_value;
        self.new_value = new_value;
        self
    }

    pub fn failed(mut self, error_code: &str, detail: &str) -> Self {
        self.result = "failed".into();
        self.error_code = Some(error_code.into());
        self.detail = detail.into();
        self
    }
}

fn journal_path() -> Result<PathBuf, StoreError> {
    Ok(persistence::data_dir()?.join("history").join("operations.jsonl"))
}

pub fn append_history(entry: &HistoryEntry) -> Result<(), StoreError> {
    let lock = JOURNAL_LOCK.get_or_init(|| Mutex::new(()));
    let _guard = lock
        .lock()
        .map_err(|_| StoreError::Io(std::io::Error::other("journal mutex poisoned")))?;

    let path = journal_path()?;
    let previous = match fs::read(&path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(error) => return Err(StoreError::Io(error)),
    };

    let line = serde_json::to_vec(entry)?;
    let required = previous.len().saturating_add(line.len()).saturating_add(1);
    let mut active = Vec::new();

    if required as u64 > MAX_JOURNAL_BYTES && !previous.is_empty() {
        let rotated = path.with_file_name("operations.previous.jsonl");
        persistence::atomic_write_replace(&rotated, &previous)?;
    } else {
        active = previous;
    }

    active.extend_from_slice(&line);
    active.push(b'\\n');
    persistence::atomic_write_replace(&path, &active)?;
    Ok(())
}

pub fn read_history() -> Result<Vec<HistoryEntry>, StoreError> {
    let path = journal_path()?;
    let contents = match fs::read(&path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(StoreError::Io(error)),
    };

    let text = String::from_utf8_lossy(&contents);
    let mut entries = Vec::new();
    let mut corrupted = Vec::new();

    for (index, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        match serde_json::from_str::<HistoryEntry>(line) {
            Ok(entry) => entries.push(entry),
            Err(error) => {
                tracing::warn!(line = index + 1, error = %error, "corrupt journal row quarantined");
                corrupted.push(format!("line {}: {}", index + 1, line));
            }
        }
    }

    if !corrupted.is_empty() {
        let corrupt_path = path.with_file_name("operations.corrupt.jsonl");
        let mut existing = match fs::read(&corrupt_path) {
            Ok(contents) => contents,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(error) => return Err(StoreError::Io(error)),
        };
        for line in corrupted {
            existing.extend_from_slice(line.as_bytes());
            existing.push(b'\\n');
        }
        persistence::atomic_write_replace(&corrupt_path, &existing)?;
    }

    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::HistoryEntry;

    #[test]
    fn legacy_history_rows_migrate_with_defaults() {
        let legacy = r#"{"action":"apply","tweak_id":"game-mode","detail":"legacy row","timestamp":"2026-01-01T00:00:00Z"}"#;
        let parsed: HistoryEntry = serde_json::from_str(legacy).expect("legacy row should deserialize");
        assert_eq!(parsed.action, "apply");
        assert_eq!(parsed.tweak_id, "game-mode");
        assert_eq!(parsed.result, "legacy");
        assert_eq!(parsed.display_name, "");
        assert!(parsed.operation_id.is_empty());
    }

    #[test]
    fn new_history_has_utc_millisecond_timestamp_and_operation_id() {
        let entry = HistoryEntry::new("apply", "game-mode", "Game Mode", "Applied");
        assert!(!entry.operation_id.is_empty());
        assert!(entry.timestamp.ends_with('Z'));
        assert!(entry.timestamp.contains('.'));
        assert_eq!(entry.result, "success");
    }
}
