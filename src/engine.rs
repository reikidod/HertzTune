use crate::{
    model::{RegistryHive, Tweak, ValueType},
    persistence::{self, BackupRecord, HistoryEntry},
};
use chrono::Utc;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum TweakError {
    #[error("Эта операция доступна только в Windows")]
    #[cfg(not(windows))]
    Unsupported,
    #[error("Не удалось сохранить резервную копию: {0}")]
    Backup(String),
    #[error("Ошибка реестра: {0}")]
    Registry(String),
    #[error("Настройка уже имеет резервную копию; сначала выполните откат")]
    AlreadyApplied,
    #[error(
        "Текущее значение изменилось после применения. Откат отменён, резервная копия сохранена."
    )]
    Conflict,
    #[error("Изменение выполнено, но не удалось записать историю: {0}")]
    HistoryAfterApply(String),
}

#[cfg(windows)]
pub fn apply(tweak: &Tweak) -> Result<(), TweakError> {
    use winreg::enums::RegType;
    let desired = match tweak.value_type {
        ValueType::String => None,
        ValueType::Dword => Some(
            tweak
                .enabled_data
                .parse::<u32>()
                .map_err(|e| TweakError::Registry(format!("Некорректное DWORD-значение: {e}")))?,
        ),
    };

    if persistence::load_backup(tweak.id)
        .map_err(|e| TweakError::Backup(e.to_string()))?
        .is_some()
    {
        return if is_applied(tweak)? {
            Ok(())
        } else {
            Err(TweakError::AlreadyApplied)
        };
    }

    let root = registry_root(tweak.hive);
    let key = root
        .open_subkey_with_flags(
            tweak.key_path,
            winreg::enums::KEY_READ | winreg::enums::KEY_WRITE,
        )
        .or_else(|_| root.create_subkey(tweak.key_path).map(|x| x.0))
        .map_err(|e| TweakError::Registry(e.to_string()))?;

    let previous = match key.get_raw_value(tweak.value_name) {
        Ok(raw) => {
            if !matches!(raw.vtype, RegType::REG_SZ | RegType::REG_DWORD) {
                return Err(TweakError::Registry(
                    "Исходный тип значения не поддерживается безопасным откатом; запись отменена"
                        .into(),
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

    let write_result = match desired {
        Some(value) => key.set_value(tweak.value_name, &value),
        None => key.set_value(tweak.value_name, &tweak.enabled_data.to_string()),
    };
    if let Err(error) = write_result {
        let cleanup = persistence::remove_backup(tweak.id);
        return match cleanup {
            Ok(()) => Err(TweakError::Registry(error.to_string())),
            Err(cleanup_error) => Err(TweakError::Backup(format!(
                "Запись не выполнена ({error}); не удалось удалить резервную копию ({cleanup_error})"
            ))),
        };
    }

    let verified = match desired {
        Some(expected) => key
            .get_value::<u32, _>(tweak.value_name)
            .map(|actual| actual == expected)
            .map_err(|e| {
                TweakError::Registry(format!("Не удалось проверить DWORD после записи: {e}"))
            })?,
        None => key
            .get_value::<String, _>(tweak.value_name)
            .map(|actual| actual == tweak.enabled_data)
            .map_err(|e| {
                TweakError::Registry(format!("Не удалось проверить строку после записи: {e}"))
            })?,
    };
    if !verified {
        restore_previous(&key, &record)?;
        persistence::remove_backup(tweak.id).map_err(|e| TweakError::Backup(e.to_string()))?;
        return Err(TweakError::Registry(
            "Проверка чтением не прошла; исходное значение восстановлено".into(),
        ));
    }

    history("apply", tweak.id, "Значение записано и проверено")
        .map_err(TweakError::HistoryAfterApply)?;
    Ok(())
}

#[cfg(windows)]
pub fn is_applied(tweak: &Tweak) -> Result<bool, TweakError> {
    use winreg::enums::RegType;
    let Some(record) =
        persistence::load_backup(tweak.id).map_err(|e| TweakError::Backup(e.to_string()))?
    else {
        return Ok(false);
    };
    let root = registry_root(tweak.hive);
    let key = root
        .open_subkey_with_flags(&record.key_path, winreg::enums::KEY_READ)
        .map_err(|e| TweakError::Registry(e.to_string()))?;
    let matches = match tweak.value_type {
        ValueType::String => key
            .get_value::<String, _>(&record.value_name)
            .map(|value| value == record.applied_value)
            .map_err(|e| TweakError::Registry(e.to_string()))?,
        ValueType::Dword => key
            .get_value::<u32, _>(&record.value_name)
            .map(|value| value.to_string() == record.applied_value)
            .map_err(|e| TweakError::Registry(e.to_string()))?,
    };
    let raw = key
        .get_raw_value(&record.value_name)
        .map_err(|e| TweakError::Registry(e.to_string()))?;
    let expected_type = match tweak.value_type {
        ValueType::String => RegType::REG_SZ,
        ValueType::Dword => RegType::REG_DWORD,
    };
    Ok(matches && raw.vtype == expected_type)
}

#[cfg(not(windows))]
pub fn is_applied(_: &Tweak) -> Result<bool, TweakError> {
    Err(TweakError::Unsupported)
}

#[cfg(not(windows))]
pub fn apply(_: &Tweak) -> Result<(), TweakError> {
    Err(TweakError::Unsupported)
}

#[cfg(windows)]
pub fn revert(tweak: &Tweak) -> Result<(), TweakError> {
    use winreg::reg_value::RegValue;
    let Some(record) = persistence::load_backup(tweak.id)
        .map_err(|e| TweakError::Backup(e.to_string()))?
    else {
        return Ok(());
    };
    let root = registry_root(tweak.hive);
    let key = root
        .open_subkey_with_flags(
            &record.key_path,
            winreg::enums::KEY_READ | winreg::enums::KEY_WRITE,
        )
        .map_err(|e| TweakError::Registry(e.to_string()))?;

    let current = match key.get_raw_value(&record.value_name) {
        Ok(raw) => Some((raw.vtype as u32, raw.bytes.into_owned())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(TweakError::Registry(e.to_string())),
    };
    let previous = record.previous_type.zip(record.previous_bytes.clone());
    let already_restored = match (&current, &previous) {
        (None, None) => true,
        (Some((current_type, current_bytes)), Some((previous_type, previous_bytes))) => {
            current_type == previous_type && current_bytes == previous_bytes
        }
        _ => false,
    };

    if !already_restored {
        let expected_type = match tweak.value_type {
            ValueType::String => winreg::enums::RegType::REG_SZ as u32,
            ValueType::Dword => winreg::enums::RegType::REG_DWORD as u32,
        };
        let expected_bytes_match = match (&current, tweak.value_type) {
            (Some((kind, bytes)), ValueType::String) if *kind == expected_type => {
                let value = key
                    .get_value::<String, _>(&record.value_name)
                    .map_err(|e| TweakError::Registry(e.to_string()))?;
                value == record.applied_value && !bytes.is_empty()
            }
            (Some((kind, _)), ValueType::Dword) if *kind == expected_type => {
                let value = key
                    .get_value::<u32, _>(&record.value_name)
                    .map_err(|e| TweakError::Registry(e.to_string()))?;
                value.to_string() == record.applied_value
            }
            _ => false,
        };
        if !expected_bytes_match {
            return Err(TweakError::Conflict);
        }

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
                key.delete_value(&record.value_name)
                    .map_err(|e| TweakError::Registry(e.to_string()))?;
            }
            _ => return Err(TweakError::Backup("Резервная копия повреждена".into())),
        }
    }

    let restored = match (record.previous_type, record.previous_bytes.as_ref()) {
        (Some(kind), Some(bytes)) => {
            let actual = key
                .get_raw_value(&record.value_name)
                .map_err(|e| TweakError::Registry(e.to_string()))?;
            actual.vtype as u32 == kind && actual.bytes.as_ref() == bytes.as_slice()
        }
        (None, None) => match key.get_raw_value(&record.value_name) {
            Ok(_) => false,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => true,
            Err(e) => return Err(TweakError::Registry(e.to_string())),
        },
        _ => return Err(TweakError::Backup("Резервная копия повреждена".into())),
    };
    if !restored {
        return Err(TweakError::Registry(
            "Проверка отката не прошла; резервная копия сохранена".into(),
        ));
    }

    history("revert", tweak.id, "Исходное значение и тип восстановлены")
        .map_err(TweakError::Backup)?;
    persistence::remove_backup(tweak.id).map_err(|e| TweakError::Backup(e.to_string()))?;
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
        _ => Err(TweakError::Backup(
            "Неизвестный тип значения реестра".into(),
        )),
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
        (None, None) => match key.delete_value(&record.value_name) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(TweakError::Registry(e.to_string())),
        },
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

#[cfg(windows)]
fn registry_root(hive: RegistryHive) -> winreg::RegKey {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    let handle = match hive {
        RegistryHive::CurrentUser => HKEY_CURRENT_USER,
        RegistryHive::LocalMachine => HKEY_LOCAL_MACHINE,
    };
    winreg::RegKey::predef(handle)
}
