use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("Не удалось определить каталог данных приложения")]
    NoDataDir,
    #[error("Ошибка файловой системы: {0}")]
    Io(#[from] std::io::Error),
    #[error("Ошибка JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Повреждена запись истории в строке {line}: {source}")]
    HistoryLine {
        line: usize,
        source: serde_json::Error,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupRecord {
    pub tweak_id: String,
    pub key_path: String,
    pub value_name: String,
    pub previous_type: Option<u32>,
    pub previous_bytes: Option<Vec<u8>>,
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
    let portable_dir = std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(|parent| parent.to_path_buf()))
        .filter(|parent| parent.join("portable.mode").is_file())
        .map(|parent| parent.join("HertzTuneData"));

    let dir = if let Some(portable_dir) = portable_dir {
        portable_dir
    } else {
        directories::ProjectDirs::from("com", "HertzTune", "HertzTune")
            .ok_or(StoreError::NoDataDir)?
            .data_dir()
            .to_path_buf()
    };
    fs::create_dir_all(dir.join("backups"))?;
    fs::create_dir_all(dir.join("history"))?;
    Ok(dir)
}

pub fn save_backup(record: &BackupRecord) -> Result<(), StoreError> {
    let path = data_dir()?
        .join("backups")
        .join(format!("{}.json", record.tweak_id));
    let temp = path.with_extension("json.tmp");
    fs::write(&temp, serde_json::to_vec_pretty(record)?)?;
    if path.exists() {
        fs::remove_file(&path)?;
    }
    fs::rename(temp, path)?;
    Ok(())
}

pub fn load_backup(id: &str) -> Result<Option<BackupRecord>, StoreError> {
    let path = data_dir()?.join("backups").join(format!("{id}.json"));
    if !path.exists() {
        return Ok(None);
    }
    Ok(Some(serde_json::from_slice(&fs::read(path)?)?))
}

pub fn remove_backup(id: &str) -> Result<(), StoreError> {
    let path = data_dir()?.join("backups").join(format!("{id}.json"));
    if path.exists() {
        fs::remove_file(path)?;
    }
    Ok(())
}

pub fn append_history(entry: &HistoryEntry) -> Result<(), StoreError> {
    use std::io::Write;
    let path = data_dir()?.join("history").join("operations.jsonl");
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    writeln!(file, "{}", serde_json::to_string(entry)?)?;
    Ok(())
}

pub fn read_history() -> Result<Vec<HistoryEntry>, StoreError> {
    let path = data_dir()?.join("history").join("operations.jsonl");
    if !path.exists() {
        return Ok(Vec::new());
    }
    let text = fs::read_to_string(path)?;
    text.lines()
        .enumerate()
        .map(|(index, line)| {
            serde_json::from_str(line).map_err(|source| StoreError::HistoryLine {
                line: index + 1,
                source,
            })
        })
        .collect()
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AppConfig {
    pub risk_acknowledged: bool,
}

pub fn load_config() -> Result<AppConfig, StoreError> {
    let path = data_dir()?.join("config.json");
    if !path.exists() {
        return Ok(AppConfig::default());
    }
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

pub fn save_config(config: &AppConfig) -> Result<(), StoreError> {
    let path = data_dir()?.join("config.json");
    let temp = path.with_extension("json.tmp");
    fs::write(&temp, serde_json::to_vec_pretty(config)?)?;
    if path.exists() {
        fs::remove_file(&path)?;
    }
    fs::rename(temp, path)?;
    Ok(())
}


#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RamConfig {
    pub auto_close_enabled: bool,
    pub force_terminate_enabled: bool,
    pub idle_minutes: u32,
    pub min_memory_mb: u32,
    pub memory_pressure_percent: u32,
    pub keep_processes: Vec<String>,
    pub auto_close_processes: Vec<String>,
}

impl Default for RamConfig {
    fn default() -> Self {
        Self {
            auto_close_enabled: false,
            force_terminate_enabled: false,
            idle_minutes: 30,
            min_memory_mb: 300,
            memory_pressure_percent: 85,
            keep_processes: Vec::new(),
            auto_close_processes: Vec::new(),
        }
    }
}

pub fn load_ram_config() -> Result<RamConfig, StoreError> {
    let path = data_dir()?.join("ram-assistant.json");
    if !path.exists() {
        return Ok(RamConfig::default());
    }
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

pub fn save_ram_config(config: &RamConfig) -> Result<(), StoreError> {
    let path = data_dir()?.join("ram-assistant.json");
    let temp = path.with_extension("json.tmp");
    fs::write(&temp, serde_json::to_vec_pretty(config)?)?;
    if path.exists() {
        fs::remove_file(&path)?;
    }
    fs::rename(temp, path)?;
    Ok(())
}
