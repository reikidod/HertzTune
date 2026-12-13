use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("Не удалось определить каталог данных приложения")] NoDataDir,
    #[error("Ошибка файловой системы: {0}")] Io(#[from] std::io::Error),
    #[error("Ошибка JSON: {0}")] Json(#[from] serde_json::Error),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupRecord {
    pub tweak_id: String,
    pub key_path: String,
    pub value_name: String,
    pub value_type: String,
    pub previous_value: Option<String>,
    pub applied_value: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub action: String,
    pub tweak_id: String,
    pub detail: String,
    pub timestamp: String,
}

pub fn data_dir() -> Result<PathBuf, StoreError> {
    let base = directories::ProjectDirs::from("com", "HertzTune", "HertzTune").ok_or(StoreError::NoDataDir)?;
    let dir = base.data_dir().to_path_buf();
    fs::create_dir_all(dir.join("backups"))?;
    fs::create_dir_all(dir.join("history"))?;
    Ok(dir)
}

pub fn save_backup(record: &BackupRecord) -> Result<(), StoreError> {
    let dir = data_dir()?.join("backups");
    let path = dir.join(format!("{}.json", record.tweak_id));
    let temp = path.with_extension("json.tmp");
    fs::write(&temp, serde_json::to_vec_pretty(record)?)?;
    fs::rename(temp, path)?;
    Ok(())
}

pub fn load_backup(id: &str) -> Result<Option<BackupRecord>, StoreError> {
    let path = data_dir()?.join("backups").join(format!("{id}.json"));
    if !path.exists() { return Ok(None); }
    Ok(Some(serde_json::from_slice(&fs::read(path)?)?))
}

pub fn remove_backup(id: &str) -> Result<(), StoreError> {
    let path = data_dir()?.join("backups").join(format!("{id}.json"));
    if path.exists() { fs::remove_file(path)?; }
    Ok(())
}

pub fn append_history(entry: &HistoryEntry) -> Result<(), StoreError> {
    use std::io::Write;
    let path = data_dir()?.join("history").join("operations.jsonl");
    let mut file = fs::OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(file, "{}", serde_json::to_string(entry)?)?;
    Ok(())
}

pub fn read_history() -> Result<Vec<HistoryEntry>, StoreError> {
    let path = data_dir()?.join("history").join("operations.jsonl");
    if !path.exists() { return Ok(Vec::new()); }
    let text = fs::read_to_string(path)?;
    Ok(text.lines().filter_map(|line| serde_json::from_str(line).ok()).collect())
}
