use serde::{Deserialize, Serialize};
use std::{fs, io::Write, path::PathBuf};
use thiserror::Error;

pub use crate::journal::HistoryEntry;

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("Не удалось определить каталог данных приложения")]
    NoDataDir,
    #[error("Ошибка файловой системы: {0}")]
    Io(#[from] std::io::Error),
    #[error("Ошибка JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Резервная копия с таким ID уже существует")]
    BackupAlreadyExists,
    #[error("Некорректный ID резервной копии")]
    InvalidBackupId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupRecord {
    pub tweak_id: String,
    pub key_path: String,
    pub value_name: String,
    #[serde(default = "default_key_existed")]
    pub key_existed: bool,
    #[serde(default)]
    pub existing_ancestors: Vec<String>,
    pub previous_type: Option<u32>,
    pub previous_bytes: Option<Vec<u8>>,
    #[serde(default)]
    pub applied_type: Option<u32>,
    #[serde(default)]
    pub applied_bytes: Option<Vec<u8>>,
    pub applied_value: String,
    pub created_at: String,
}

fn default_key_existed() -> bool {
    true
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

fn valid_backup_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

pub fn save_backup(record: &BackupRecord) -> Result<(), StoreError> {
    if !valid_backup_id(&record.tweak_id) {
        return Err(StoreError::InvalidBackupId);
    }
    let directory = data_dir()?.join("backups");
    let path = directory.join(format!("{}.json", record.tweak_id));
    if path.exists() {
        return Err(StoreError::BackupAlreadyExists);
    }

    let temp = directory.join(format!(
        ".{}.{}.tmp",
        record.tweak_id,
        std::process::id()
    ));
    let bytes = serde_json::to_vec_pretty(record)?;
    let write_result = (|| {
        let mut file = fs::OpenOptions::new().write(true).create_new(true).open(&temp)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        drop(file);
        // A hard link is an atomic create-if-absent operation on the same volume.
        fs::hard_link(&temp, &path)?;
        fs::remove_file(&temp)?;
        Ok::<(), std::io::Error>(())
    })();
    if write_result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    match write_result {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            Err(StoreError::BackupAlreadyExists)
        }
        Err(error) => Err(StoreError::Io(error)),
    }
}

pub fn load_backup(id: &str) -> Result<Option<BackupRecord>, StoreError> {
    if !valid_backup_id(id) {
        return Err(StoreError::InvalidBackupId);
    }
    let path = data_dir()?.join("backups").join(format!("{id}.json"));
    match fs::read(path) {
        Ok(contents) => Ok(Some(serde_json::from_slice(&contents)?)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(StoreError::Io(error)),
    }
}

pub fn remove_backup(id: &str) -> Result<(), StoreError> {
    if !valid_backup_id(id) {
        return Err(StoreError::InvalidBackupId);
    }
    let path = data_dir()?.join("backups").join(format!("{id}.json"));
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(StoreError::Io(error)),
    }
}

pub fn append_history(entry: &HistoryEntry) -> Result<(), StoreError> {
    crate::journal::append_history(entry)
}

pub fn read_history() -> Result<Vec<HistoryEntry>, StoreError> {
    crate::journal::read_history()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub risk_acknowledged: bool,
    pub telemetry_interval_secs: u64,
    pub compact_mode: bool,
    pub animations_enabled: bool,
    pub accent_index: u8,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            risk_acknowledged: false,
            telemetry_interval_secs: 1,
            compact_mode: false,
            animations_enabled: true,
            accent_index: 0,
        }
    }
}

pub fn load_config() -> Result<AppConfig, StoreError> {
    let path = data_dir()?.join("config.json");
    match fs::read(path) {
        Ok(contents) => Ok(serde_json::from_slice(&contents)?),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(AppConfig::default()),
        Err(error) => Err(StoreError::Io(error)),
    }
}

pub fn save_config(config: &AppConfig) -> Result<(), StoreError> {
    let path = data_dir()?.join("config.json");
    atomic_write_replace(&path, &serde_json::to_vec_pretty(config)?)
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

impl RamConfig {
    pub fn validate_and_normalize(&mut self) {
        self.idle_minutes = self.idle_minutes.clamp(5, 240);
        self.min_memory_mb = self.min_memory_mb.clamp(100, 4096);
        self.memory_pressure_percent = self.memory_pressure_percent.clamp(60, 95);

        fn normalize(values: &mut Vec<String>) {
            let mut seen = std::collections::HashSet::new();
            values.retain_mut(|value| {
                *value = value.trim().to_ascii_lowercase();
                !value.is_empty()
                    && value.len() <= 128
                    && !value.chars().any(|character| matches!(character, '\\' | '/' | ':'))
                    && seen.insert(value.clone())
            });
        }
        normalize(&mut self.keep_processes);
        normalize(&mut self.auto_close_processes);
        let keep = self.keep_processes.iter().cloned().collect::<std::collections::HashSet<_>>();
        self.auto_close_processes.retain(|name| !keep.contains(name));
    }
}

pub fn load_ram_config() -> Result<RamConfig, StoreError> {
    let path = data_dir()?.join("ram-assistant.json");
    let mut config = match fs::read(path) {
        Ok(contents) => serde_json::from_slice(&contents)?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => RamConfig::default(),
        Err(error) => return Err(StoreError::Io(error)),
    };
    config.validate_and_normalize();
    Ok(config)
}

pub fn save_ram_config(config: &RamConfig) -> Result<(), StoreError> {
    let path = data_dir()?.join("ram-assistant.json");
    let mut validated = config.clone();
    validated.validate_and_normalize();
    atomic_write_replace(&path, &serde_json::to_vec_pretty(&validated)?)
}

pub(crate) fn atomic_write_replace(path: &std::path::Path, contents: &[u8]) -> Result<(), StoreError> {
    let parent = path.parent().ok_or(StoreError::NoDataDir)?;
    fs::create_dir_all(parent)?;
    let temp = parent.join(format!(
        ".{}.{}.{}.tmp",
        path.file_name().and_then(|name| name.to_str()).unwrap_or("data"),
        std::process::id(),
        crate::journal::next_temp_id()
    ));
    let mut file = fs::OpenOptions::new().write(true).create_new(true).open(&temp)?;
    file.write_all(contents)?;
    file.sync_all()?;
    drop(file);
    if let Err(error) = atomic_replace(path, &temp) {
        let _ = fs::remove_file(&temp);
        return Err(error);
    }
    Ok(())
}

pub(crate) fn atomic_replace(destination: &std::path::Path, source: &std::path::Path) -> Result<(), StoreError> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::{
            MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
        };
        let source_wide = source.as_os_str().encode_wide().chain(std::iter::once(0)).collect::<Vec<_>>();
        let destination_wide = destination.as_os_str().encode_wide().chain(std::iter::once(0)).collect::<Vec<_>>();
        // SAFETY: Both UTF-16 paths are NUL-terminated and remain alive for the call.
        if unsafe {
            MoveFileExW(
                source_wide.as_ptr(),
                destination_wide.as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        } == 0 {
            return Err(StoreError::Io(std::io::Error::last_os_error()));
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        fs::rename(source, destination)?;
        Ok(())
    }
}


#[cfg(test)]
mod tests {
    use super::RamConfig;

    #[test]
    fn app_config_migrates_legacy_json_with_defaults() {
        let config: super::AppConfig = serde_json::from_str(r#"{"risk_acknowledged":true}"#)
            .expect("legacy app config should remain readable");
        assert!(config.risk_acknowledged);
        assert_eq!(config.telemetry_interval_secs, 1);
        assert!(!config.compact_mode);
        assert!(config.animations_enabled);
        assert_eq!(config.accent_index, 0);
    }

    #[test]
    fn app_config_round_trips_new_preferences() {
        let config = super::AppConfig {
            risk_acknowledged: true,
            telemetry_interval_secs: 3,
            compact_mode: true,
            animations_enabled: false,
            accent_index: 2,
        };
        let encoded = serde_json::to_string(&config).expect("config should serialize");
        let decoded: super::AppConfig =
            serde_json::from_str(&encoded).expect("config should deserialize");
        assert_eq!(decoded, config);
    }

    #[test]
    fn ram_config_ranges_and_process_lists_are_normalized() {
        let mut config = RamConfig {
            idle_minutes: 0,
            min_memory_mb: 99_999,
            memory_pressure_percent: 10,
            keep_processes: vec![" Notepad.exe ".into(), "notepad.exe".into()],
            auto_close_processes: vec!["NOTEPAD.EXE".into(), "calc.exe".into()],
            ..RamConfig::default()
        };
        config.validate_and_normalize();
        assert_eq!(config.idle_minutes, 5);
        assert_eq!(config.min_memory_mb, 4096);
        assert_eq!(config.memory_pressure_percent, 60);
        assert_eq!(config.keep_processes, vec!["notepad.exe"]);
        assert_eq!(config.auto_close_processes, vec!["calc.exe"]);
    }
}
