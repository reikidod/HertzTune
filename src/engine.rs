use crate::{
    model::{Tweak, ValueType},
    persistence::{self, BackupRecord, HistoryEntry},
};
use chrono::Utc;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum TweakError {
    #[error("Эта операция доступна только в Windows")]
    Unsupported,
    #[error("Не удалось сохранить резервную копию: {0}")]
    Backup(String),
    #[error("Ошибка реестра: {0}")]
    Registry(String),
    #[error("Настройка уже применена; сначала выполните откат")]
    AlreadyApplied,
    #[error("Нет резервной копии для отката")]
    NoBackup,
    #[error("Изменение выполнено, но не удалось записать историю: {0}")]
    HistoryAfterApply(String),
}

#[cfg(windows)]
pub fn apply(tweak: &Tweak) -> Result<(), TweakError> {
    use winreg::{
        enums::{HKEY_CURRENT_USER, RegType},
        RegKey,
    };
    let root = RegKey::predef(HKEY_CURRENT_USER);
    let key = root
        .open_subkey_with_flags(
            tweak.key_path,
            winreg::enums::KEY_READ | winreg::enums::KEY_WRITE,
        )
        .or_else(|_| root.create_subkey(tweak.key_path).map(|x| x.0))
        .map_err(|e| TweakError::Registry(e.to_string()))?;

    if persistence::load_backup(tweak.id)
        .map_err(|e| TweakError::Backup(e.to_string()))?
        .is_some()
    {
        return Err(TweakError::AlreadyApplied);
    }

    let previous = match key.get_raw_value(tweak.value_name) {
        Ok(raw) => {
            if !matches!(raw.vtype, RegType::REG_SZ | RegType::REG_DWORD) {
                return Err(TweakError::Registry(
                    "Исходный тип значения не поддерживается безопасным откатом; запись отменена".into(),
                ));
            }
            Some((raw.vtype as u32, raw.bytes.into_owned()))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(TweakError::Registry(e.to_string())),
    };

    let record = BackupRecord {
        tweak_id: tweak.id.into(),
        key_path: tweak.key_path.into(),
        value_name: tweak.value_name.into(),
        previous_type: previous.as_ref().map(|(kind, _)| *kind),
        previous_bytes: previous.map(|(_, bytes)| bytes),
        applied_value: tweak.enabled_data.into(),
        created_at: Utc::now().to_rfc3339(),
    };

    persistence::save_backup(&record).map_err(|e| TweakError::Backup(e.to_string()))?;

    let write_result = match tweak.value_type {
        ValueType::String => key.set_value(tweak.value_name, &tweak.enabled_data.to_string()),
        ValueType::Dword => key.set_value(
            tweak.value_name,
            &tweak
                .enabled_data
                .parse::<u32>()
                .map_err(|e| TweakError::Registry(e.to_string()))?,
        ),
    };
    if let Err(error) = write_result {
        return Err(TweakError::Registry(error.to_string()));
    }

    let verified = match tweak.value_type {
        ValueType::String => key
            .get_value::<String, _>(tweak.value_name)
            .map(|value| value == tweak.enabled_data),
        ValueType::Dword => key
            .get_value::<u32, _>(tweak.value_name)
            .map(|value| value.to_string() == tweak.enabled_data),
    };
    if !verified.unwrap_or(false) {
        restore_previous(&key, &record)?;
        persistence::remove_backup(tweak.id)
            .map_err(|e| TweakError::Backup(e.to_string()))?;
        return Err(TweakError::Registry(
            "Проверка чтением не прошла; исходное значение восстановлено".into(),
        ));
    }

    history("apply", tweak.id, "Значение записано и проверено")
        .map_err(TweakError::HistoryAfterApply)?;
    Ok(())
}

#[cfg(not(windows))]
pub fn apply(_: &Tweak) -> Result<(), TweakError> {
    Err(TweakError::Unsupported)
}

#[cfg(windows)]
pub fn revert(tweak: &Tweak) -> Result<(), TweakError> {
    use winreg::{enums::HKEY_CURRENT_USER, reg_value::RegValue, RegKey};
    let record = persistence::load_backup(tweak.id)
        .map_err(|e| TweakError::Backup(e.to_string()))?
        .ok_or(TweakError::NoBackup)?;
    let root = RegKey::predef(HKEY_CURRENT_USER);
    let key = root
        .open_subkey_with_flags(
            &record.key_path,
            winreg::enums::KEY_READ | winreg::enums::KEY_WRITE,
        )
        .map_err(|e| TweakError::Registry(e.to_string()))?;

    match (record.previous_type, record.previous_bytes) {
        (Some(kind), Some(bytes)) => {
            let vtype = registry_type(kind)?;
            let raw = RegValue {
                vtype,
                bytes: bytes.into(),
            };
            key.set_raw_value(&record.value_name, &raw)
                .map_err(|e| TweakError::Registry(e.to_string()))?;
        }
        (None, None) => {
            match key.delete_value(&record.value_name) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(TweakError::Registry(e.to_string())),
            }
        }
        _ => return Err(TweakError::Backup("Резервная копия повреждена".into())),
    }

    persistence::remove_backup(tweak.id).map_err(|e| TweakError::Backup(e.to_string()))?;
    history("revert", tweak.id, "Исходное значение и тип восстановлены")
        .map_err(|e| TweakError::Backup(e))?;
    Ok(())
}

#[cfg(windows)]
fn registry_type(kind: u32) -> Result<winreg::enums::RegType, TweakError> {
    use winreg::enums::RegType;
    match kind {
        0 => Ok(RegType::REG_NONE),
        1 => Ok(RegType::REG_SZ),
        2 => Ok(RegType::REG_EXPAND_SZ),
        3 => Ok(RegType::REG_BINARY),
        4 => Ok(RegType::REG_DWORD),
        5 => Ok(RegType::REG_DWORD_BIG_ENDIAN),
        6 => Ok(RegType::REG_LINK),
        7 => Ok(RegType::REG_MULTI_SZ),
        8 => Ok(RegType::REG_RESOURCE_LIST),
        9 => Ok(RegType::REG_FULL_RESOURCE_DESCRIPTOR),
        10 => Ok(RegType::REG_RESOURCE_REQUIREMENTS_LIST),
        11 => Ok(RegType::REG_QWORD),
        _ => Err(TweakError::Backup("Неизвестный тип значения реестра".into())),
    }
}

#[cfg(windows)]
fn restore_previous(key: &winreg::RegKey, record: &BackupRecord) -> Result<(), TweakError> {
    use winreg::reg_value::RegValue;
    match (record.previous_type, record.previous_bytes.clone()) {
        (Some(kind), Some(bytes)) => {
            let raw = RegValue {
                vtype: registry_type(kind)?,
                bytes: bytes.into(),
            };
            key.set_raw_value(&record.value_name, &raw)
                .map_err(|e| TweakError::Registry(e.to_string()))?;
        }
        (None, None) => {
            let _ = key.delete_value(&record.value_name);
        }
        _ => return Err(TweakError::Backup("Резервная копия повреждена".into())),
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn revert(_: &Tweak) -> Result<(), TweakError> {
    Err(TweakError::Unsupported)
}

fn history(action: &str, id: &str, detail: &str) -> Result<(), String> {
    persistence::append_history(&HistoryEntry {
        action: action.into(),
        tweak_id: id.into(),
        detail: detail.into(),
        timestamp: Utc::now().to_rfc3339(),
    })
    .map_err(|e| e.to_string())
}
