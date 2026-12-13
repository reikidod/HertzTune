use crate::{model::{Tweak, ValueType}, persistence::{self, BackupRecord, HistoryEntry}};
use chrono::Utc;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum TweakError {
    #[error("Эта операция доступна только в Windows")] Unsupported,
    #[error("Не удалось сохранить резервную копию: {0}")] Backup(String),
    #[error("Ошибка реестра: {0}")] Registry(String),
    #[error("Нет резервной копии для отката")] NoBackup,
}

#[cfg(windows)]
pub fn apply(tweak: &Tweak) -> Result<(), TweakError> {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    let root = RegKey::predef(HKEY_CURRENT_USER);
    let key = root.open_subkey_with_flags(tweak.key_path, winreg::enums::KEY_READ | winreg::enums::KEY_WRITE)
        .or_else(|_| root.create_subkey(tweak.key_path).map(|x| x.0))
        .map_err(|e| TweakError::Registry(e.to_string()))?;
    let previous = match tweak.value_type {
        ValueType::String => key.get_value::<String, _>(tweak.value_name).ok().map(|v| format!("S:{v}")),
        ValueType::Dword => key.get_value::<u32, _>(tweak.value_name).ok().map(|v| format!("D:{v}")),
    };
    let record = BackupRecord {
        tweak_id:tweak.id.into(), key_path:tweak.key_path.into(), value_name:tweak.value_name.into(),
        value_type:match tweak.value_type { ValueType::String=>"String", ValueType::Dword=>"Dword" }.into(),
        previous_value:previous, applied_value:tweak.enabled_data.into(), created_at:Utc::now().to_rfc3339(),
    };
    persistence::save_backup(&record).map_err(|e| TweakError::Backup(e.to_string()))?;
    let write = match tweak.value_type {
        ValueType::String => key.set_value(tweak.value_name, &tweak.enabled_data.to_string()),
        ValueType::Dword => key.set_value(tweak.value_name, &tweak.enabled_data.parse::<u32>().map_err(|e| TweakError::Registry(e.to_string()))?),
    };
    if let Err(e) = write {
        return Err(TweakError::Registry(e.to_string()));
    }
    history("apply", tweak.id, "Значение записано")?;
    Ok(())
}

#[cfg(not(windows))]
pub fn apply(_: &Tweak) -> Result<(), TweakError> { Err(TweakError::Unsupported) }

#[cfg(windows)]
pub fn revert(tweak: &Tweak) -> Result<(), TweakError> {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    let record = persistence::load_backup(tweak.id).map_err(|e| TweakError::Backup(e.to_string()))?.ok_or(TweakError::NoBackup)?;
    let root = RegKey::predef(HKEY_CURRENT_USER);
    let key = root.open_subkey_with_flags(&record.key_path, winreg::enums::KEY_READ | winreg::enums::KEY_WRITE)
        .map_err(|e| TweakError::Registry(e.to_string()))?;
    if let Some(value) = record.previous_value {
        if let Some(v) = value.strip_prefix("S:") { key.set_value(&record.value_name, &v.to_string()).map_err(|e| TweakError::Registry(e.to_string()))?; }
        else if let Some(v) = value.strip_prefix("D:") { key.set_value(&record.value_name, &v.parse::<u32>().map_err(|e| TweakError::Registry(e.to_string()))?).map_err(|e| TweakError::Registry(e.to_string()))?; }
    } else {
        key.delete_value(&record.value_name).map_err(|e| TweakError::Registry(e.to_string()))?;
    }
    persistence::remove_backup(tweak.id).map_err(|e| TweakError::Backup(e.to_string()))?;
    history("revert", tweak.id, "Исходное значение восстановлено")?;
    Ok(())
}

#[cfg(not(windows))]
pub fn revert(_: &Tweak) -> Result<(), TweakError> { Err(TweakError::Unsupported) }

fn history(action: &str, id: &str, detail: &str) -> Result<(), TweakError> {
    persistence::append_history(&HistoryEntry { action:action.into(), tweak_id:id.into(), detail:detail.into(), timestamp:Utc::now().to_rfc3339() })
        .map_err(|e| TweakError::Backup(e.to_string()))
}
