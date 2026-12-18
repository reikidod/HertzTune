use crate::{
    model::{self, RegistryHive, Tweak, ValueType},
    persistence::{self, BackupRecord, HistoryEntry},
    registry::{RegistryBackend, RegistryError, RegistrySnapshot, RegistryValue, SystemRegistry, REG_DWORD, REG_SZ},
};
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TweakState {
    Applied,
    NotApplied,
    PartiallyApplied,
    Drifted,
}

#[derive(Debug, Error)]
pub enum TweakError {
    #[allow(dead_code)]
    #[error("Эта операция доступна только в Windows")]
    Unsupported,
    #[error("Необходимы права администратора для изменения HKLM (NeedsElevation)")]
    NeedsElevation,
    #[error("Каталог твиков содержит некорректную запись: {0}")]
    InvalidCatalog(String),
    #[error("Не удалось сохранить резервную копию: {0}")]
    Backup(String),
    #[error("Ошибка реестра: {0}")]
    Registry(String),
    #[error("Настройка уже имеет резервную копию; сначала выполните откат")]
    AlreadyApplied,
    #[error("Текущее значение изменилось после применения. Откат отменён, резервная копия сохранена.")]
    Conflict,
    #[error("Операция отменена: {cause}. Откат: {rollback}")]
    TransactionFailed { cause: String, rollback: String },
    #[allow(dead_code)]
    #[error("Операция отменена из-за ошибки журнала: {0}")]
    HistoryAfterApply(String),
}

trait OperationStore {
    fn load_backup(&self, id: &str) -> Result<Option<BackupRecord>, String>;
    fn save_backup(&self, record: &BackupRecord) -> Result<(), String>;
    fn remove_backup(&self, id: &str) -> Result<(), String>;
    fn append_history(&self, entry: &HistoryEntry) -> Result<(), String>;
}

struct FileOperationStore;

impl OperationStore for FileOperationStore {
    fn load_backup(&self, id: &str) -> Result<Option<BackupRecord>, String> {
        persistence::load_backup(id).map_err(|error| error.to_string())
    }
    fn save_backup(&self, record: &BackupRecord) -> Result<(), String> {
        persistence::save_backup(record).map_err(|error| error.to_string())
    }
    fn remove_backup(&self, id: &str) -> Result<(), String> {
        persistence::remove_backup(id).map_err(|error| error.to_string())
    }
    fn append_history(&self, entry: &HistoryEntry) -> Result<(), String> {
        persistence::append_history(entry).map_err(|error| error.to_string())
    }
}

fn validate_backup_reference(tweak: &Tweak, record: &BackupRecord) -> Result<(), TweakError> {
    if record.tweak_id != tweak.id
        || record.key_path != tweak.key_path
        || record.value_name != tweak.value_name
    {
        return Err(TweakError::Backup(
            "Резервная копия не соответствует ID или пути текущей настройки".into(),
        ));
    }
    Ok(())
}

fn original_snapshot(record: &BackupRecord) -> Result<RegistrySnapshot, TweakError> {
    let value = match (record.previous_type, record.previous_bytes.clone()) {
        (Some(kind), Some(bytes)) => Some(RegistryValue { kind, bytes }),
        (None, None) => None,
        _ => return Err(TweakError::Backup("Резервная копия повреждена".into())),
    };
    Ok(RegistrySnapshot {
        key_existed: record.key_existed,
        existing_ancestors: record.existing_ancestors.clone(),
        value,
    })
}

fn applied_value_from_backup(
    record: &BackupRecord,
    fallback: &RegistryValue,
) -> Result<RegistryValue, TweakError> {
    match (record.applied_type, record.applied_bytes.clone()) {
        (Some(kind), Some(bytes)) => Ok(RegistryValue { kind, bytes }),
        (None, None) => Ok(fallback.clone()),
        _ => Err(TweakError::Backup("Запись применённого значения в резервной копии повреждена".into())),
    }
}

pub fn apply(tweak: &Tweak) -> Result<(), TweakError> {
    apply_with(tweak, &SystemRegistry, &FileOperationStore)
}

fn apply_with<B: RegistryBackend, S: OperationStore>(
    tweak: &Tweak,
    backend: &B,
    store: &S,
) -> Result<(), TweakError> {
    model::validate_tweak(tweak).map_err(|error| TweakError::InvalidCatalog(error.to_string()))?;
    ensure_write_access(tweak.hive, backend)?;
    let desired = desired_value(tweak)?;
    let current = backend
        .read_snapshot(tweak.hive, tweak.key_path, tweak.value_name)
        .map_err(map_registry_error)?;

    if let Some(existing) = store.load_backup(tweak.id).map_err(TweakError::Backup)? {
        validate_backup_reference(tweak, &existing)?;
        let recorded_applied = applied_value_from_backup(&existing, &desired)?;
        if current.key_existed && current.value.as_ref() == Some(&recorded_applied) {
            return Ok(());
        }

        let original = original_snapshot(&existing)?;
        if current == original {
            // Previous operation rolled back but could not remove its backup.
            // It is safe to remove this stale record and capture a fresh snapshot.
            store.remove_backup(tweak.id).map_err(TweakError::Backup)?;
        } else {
            return Err(TweakError::AlreadyApplied);
        }
    }

    let record = BackupRecord {
        tweak_id: tweak.id.into(),
        key_path: tweak.key_path.into(),
        value_name: tweak.value_name.into(),
        key_existed: current.key_existed,
        existing_ancestors: current.existing_ancestors.clone(),
        previous_type: current.value.as_ref().map(|value| value.kind),
        previous_bytes: current.value.as_ref().map(|value| value.bytes.clone()),
        applied_type: Some(desired.kind),
        applied_bytes: Some(desired.bytes.clone()),
        applied_value: tweak.enabled_data.into(),
        created_at: chrono::Utc::now()
            .to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
    };
    store.save_backup(&record).map_err(TweakError::Backup)?;

    if let Err(error) = backend.write_value(tweak.hive, tweak.key_path, tweak.value_name, &desired) {
        return rollback_failed_apply(
            tweak,
            &current,
            backend,
            store,
            format_registry_error(error),
        );
    }

    let verified = backend
        .read_snapshot(tweak.hive, tweak.key_path, tweak.value_name)
        .map(|snapshot| snapshot.key_existed && snapshot.value.as_ref() == Some(&desired));
    match verified {
        Ok(true) => {}
        Ok(false) => {
            return rollback_failed_apply(
                tweak,
                &current,
                backend,
                store,
                "Записанное значение не совпало с ожидаемым при повторном чтении".into(),
            );
        }
        Err(error) => {
            return rollback_failed_apply(
                tweak,
                &current,
                backend,
                store,
                format!("Не удалось проверить запись: {}", format_registry_error(error)),
            );
        }
    }

    let old_text = snapshot_value_label(&current).unwrap_or_else(|| "<отсутствовало>".into());
    let entry = HistoryEntry::new(
        "apply",
        tweak.id,
        tweak.name,
        "Значение записано и проверено повторным чтением",
    )
    .with_values(Some(old_text), Some(tweak.enabled_data.into()));
    if let Err(error) = store.append_history(&entry) {
        return rollback_failed_apply(tweak, &current, backend, store, format!("Журнал: {error}"));
    }

    tracing::info!(tweak_id = tweak.id, hive = ?tweak.hive, "registry tweak applied");
    Ok(())
}

fn rollback_failed_apply<B: RegistryBackend, S: OperationStore>(
    tweak: &Tweak,
    original: &RegistrySnapshot,
    backend: &B,
    store: &S,
    cause: String,
) -> Result<(), TweakError> {
    let rollback = backend.restore_snapshot(tweak.hive, tweak.key_path, tweak.value_name, original);
    let (rollback_detail, code) = match rollback {
        Ok(()) => match store.remove_backup(tweak.id) {
            Ok(()) => ("исходное состояние восстановлено".to_string(), "APPLY_ROLLED_BACK"),
            Err(error) => (
                format!("значение восстановлено, но резервную копию удалить не удалось: {error}"),
                "APPLY_ROLLED_BACK_BACKUP_RETAINED",
            ),
        },
        Err(error) => {
            tracing::error!(tweak_id = tweak.id, error = %error, "automatic registry rollback failed");
            (
                format!("ОШИБКА: {error}. Резервная копия сохранена для ручного восстановления"),
                "APPLY_ROLLBACK_FAILED",
            )
        }
    };

    let failed_entry = HistoryEntry::new(
        "apply",
        tweak.id,
        tweak.name,
        "Операция завершилась ошибкой; выполнена попытка автоматического отката",
    )
    .with_values(
        snapshot_value_label(original),
        Some(tweak.enabled_data.into()),
    )
    .failed(code, &cause);
    if let Err(error) = store.append_history(&failed_entry) {
        tracing::error!(tweak_id = tweak.id, error = %error, "failed operation could not be journaled");
    }

    Err(TweakError::TransactionFailed {
        cause,
        rollback: rollback_detail,
    })
}

pub fn inspect_state(tweak: &Tweak) -> Result<TweakState, TweakError> {
    inspect_state_with(tweak, &SystemRegistry, &FileOperationStore)
}

fn inspect_state_with<B: RegistryBackend, S: OperationStore>(
    tweak: &Tweak,
    backend: &B,
    store: &S,
) -> Result<TweakState, TweakError> {
    model::validate_tweak(tweak).map_err(|error| TweakError::InvalidCatalog(error.to_string()))?;
    let current = backend
        .read_snapshot(tweak.hive, tweak.key_path, tweak.value_name)
        .map_err(map_registry_error)?;
    let desired = desired_value(tweak)?;
    let Some(record) = store.load_backup(tweak.id).map_err(TweakError::Backup)? else {
        return Ok(if current.key_existed && current.value.as_ref() == Some(&desired) {
            TweakState::Drifted
        } else {
            TweakState::NotApplied
        });
    };
    validate_backup_reference(tweak, &record)?;

    let applied = applied_value_from_backup(&record, &desired)?;
    let previous_snapshot = original_snapshot(&record)?;

    if current.key_existed && current.value.as_ref() == Some(&applied) {
        Ok(TweakState::Applied)
    } else if current == previous_snapshot {
        Ok(TweakState::NotApplied)
    } else if current.key_existed != record.key_existed {
        Ok(TweakState::PartiallyApplied)
    } else {
        Ok(TweakState::Drifted)
    }
}

#[allow(dead_code)] // Compatibility API retained for callers outside the current UI.
pub fn is_applied(tweak: &Tweak) -> Result<bool, TweakError> {
    Ok(inspect_state(tweak)? == TweakState::Applied)
}

#[allow(dead_code)] // Dry-run API retained for the UI integration layer.
pub fn preview_apply(tweak: &Tweak) -> Result<(Option<String>, String), TweakError> {
    model::validate_tweak(tweak).map_err(|error| TweakError::InvalidCatalog(error.to_string()))?;
    let current = SystemRegistry
        .read_snapshot(tweak.hive, tweak.key_path, tweak.value_name)
        .map_err(map_registry_error)?;
    Ok((snapshot_value_label(&current), tweak.enabled_data.into()))
}

pub fn revert(tweak: &Tweak) -> Result<(), TweakError> {
    revert_with(tweak, &SystemRegistry, &FileOperationStore)
}

fn revert_with<B: RegistryBackend, S: OperationStore>(
    tweak: &Tweak,
    backend: &B,
    store: &S,
) -> Result<(), TweakError> {
    model::validate_tweak(tweak).map_err(|error| TweakError::InvalidCatalog(error.to_string()))?;
    ensure_write_access(tweak.hive, backend)?;
    let Some(record) = store.load_backup(tweak.id).map_err(TweakError::Backup)? else {
        return Ok(());
    };
    validate_backup_reference(tweak, &record)?;

    let current = backend
        .read_snapshot(tweak.hive, &record.key_path, &record.value_name)
        .map_err(map_registry_error)?;
    let original = original_snapshot(&record)?;
    let applied = applied_value_from_backup(&record, &desired_value(tweak)?)?;

    if current == original {
        store.remove_backup(tweak.id).map_err(TweakError::Backup)?;
        let entry = HistoryEntry::new(
            "revert",
            tweak.id,
            tweak.name,
            "Исходное состояние уже восстановлено; резервная копия удалена",
        );
        store.append_history(&entry).map_err(TweakError::Backup)?;
        return Ok(());
    }
    if !current.key_existed || current.value.as_ref() != Some(&applied) {
        let entry = HistoryEntry::new(
            "revert",
            tweak.id,
            tweak.name,
            "Откат отменён: текущее состояние отличается от сохранённого применённого значения",
        )
        .failed("STATE_CONFLICT", "Текущее значение реестра было изменено после применения");
        if let Err(error) = store.append_history(&entry) {
            tracing::error!(tweak_id = tweak.id, error = %error, "revert conflict could not be journaled");
        }
        return Err(TweakError::Conflict);
    }

    if let Err(error) =
        backend.restore_snapshot(tweak.hive, &record.key_path, &record.value_name, &original)
    {
        let message = format_registry_error(error);
        let entry = HistoryEntry::new("revert", tweak.id, tweak.name, "Ошибка при восстановлении исходного значения")
            .failed("REGISTRY_RESTORE_FAILED", &message);
        if let Err(journal_error) = store.append_history(&entry) {
            tracing::error!(tweak_id = tweak.id, error = %journal_error, "revert failure could not be journaled");
        }
        return Err(TweakError::Registry(message));
    }

    let verified = match backend.read_snapshot(tweak.hive, &record.key_path, &record.value_name) {
        Ok(snapshot) => snapshot,
        Err(error) => {
            let cause = format!("Не удалось проверить результат отката: {}", format_registry_error(error));
            let rollback = backend.restore_snapshot(
                tweak.hive,
                &record.key_path,
                &record.value_name,
                &current,
            );
            let rollback_message = rollback
                .map(|_| "применённое состояние восстановлено".to_string())
                .unwrap_or_else(|rollback_error| format!("ОШИБКА: {rollback_error}; резервная копия сохранена"));
            let entry = HistoryEntry::new("revert", tweak.id, tweak.name, "Проверка отката завершилась ошибкой")
                .failed("REVERT_VERIFY_FAILED", &cause);
            if let Err(journal_error) = store.append_history(&entry) {
                tracing::error!(tweak_id = tweak.id, error = %journal_error, "revert verification failure could not be journaled");
            }
            return Err(TweakError::TransactionFailed {
                cause,
                rollback: rollback_message,
            });
        }
    };
    if verified != original {
        let rollback = backend.restore_snapshot(
            tweak.hive,
            &record.key_path,
            &record.value_name,
            &current,
        );
        let cause = "Откат не прошёл проверку повторным чтением".to_string();
        let rollback_message = rollback
            .map(|_| "применённое состояние восстановлено".to_string())
            .unwrap_or_else(|error| format!("не удалось вернуть применённое состояние: {error}"));
        let entry = HistoryEntry::new(
            "revert",
            tweak.id,
            tweak.name,
            "Откат не прошёл проверку повторным чтением",
        )
        .failed("REVERT_VERIFY_MISMATCH", &cause);
        if let Err(journal_error) = store.append_history(&entry) {
            tracing::error!(tweak_id = tweak.id, error = %journal_error, "revert mismatch could not be journaled");
        }
        return Err(TweakError::TransactionFailed {
            cause,
            rollback: rollback_message,
        });
    }

    let entry = HistoryEntry::new(
        "revert",
        tweak.id,
        tweak.name,
        "Исходное значение и состояние ключа восстановлены и проверены",
    )
    .with_values(Some(tweak.enabled_data.into()), Some(snapshot_value_label(&original).unwrap_or_else(|| "<отсутствовало>".into())));
    if let Err(error) = store.append_history(&entry) {
        let rollback = backend.restore_snapshot(
            tweak.hive,
            &record.key_path,
            &record.value_name,
            &current,
        );
        return Err(TweakError::TransactionFailed {
            cause: format!("Не удалось записать журнал: {error}"),
            rollback: rollback
                .map(|_| "применённое состояние восстановлено; резервная копия сохранена".into())
                .unwrap_or_else(|rollback_error| format!("ОШИБКА: {rollback_error}; резервная копия сохранена")),
        });
    }

    store.remove_backup(tweak.id).map_err(TweakError::Backup)?;
    tracing::info!(tweak_id = tweak.id, hive = ?tweak.hive, "registry tweak reverted");
    Ok(())
}

fn ensure_write_access<B: RegistryBackend>(hive: RegistryHive, backend: &B) -> Result<(), TweakError> {
    if hive == RegistryHive::LocalMachine
        && !backend.is_elevated().map_err(map_registry_error)?
    {
        return Err(TweakError::NeedsElevation);
    }
    Ok(())
}

fn desired_value(tweak: &Tweak) -> Result<RegistryValue, TweakError> {
    match tweak.value_type {
        ValueType::Dword => {
            let value = tweak.enabled_data.parse::<u32>().map_err(|error| {
                TweakError::InvalidCatalog(format!("{}: некорректный DWORD: {error}", tweak.id))
            })?;
            Ok(RegistryValue {
                kind: REG_DWORD,
                bytes: value.to_le_bytes().to_vec(),
            })
        }
        ValueType::String => {
            let mut bytes = tweak
                .enabled_data
                .encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<_>>();
            bytes.extend_from_slice(&[0, 0]);
            Ok(RegistryValue {
                kind: REG_SZ,
                bytes,
            })
        }
    }
}

fn snapshot_value_label(snapshot: &RegistrySnapshot) -> Option<String> {
    let value = snapshot.value.as_ref()?;
    match value.kind {
        REG_DWORD if value.bytes.len() == 4 => Some(
            u32::from_le_bytes(value.bytes.as_slice().try_into().ok()?).to_string(),
        ),
        REG_SZ => {
            let (chunks, _) = value.bytes.as_slice().as_chunks::<2>();
            let words = chunks
                .iter()
                .map(|chunk| u16::from_le_bytes(*chunk))
                .take_while(|word| *word != 0)
                .collect::<Vec<_>>();
            Some(String::from_utf16_lossy(&words))
        }
        _ => Some(format!("<registry type {}: {} bytes>", value.kind, value.bytes.len())),
    }
}

fn map_registry_error(error: RegistryError) -> TweakError {
    match error {
        RegistryError::AccessDenied => TweakError::NeedsElevation,
        other => TweakError::Registry(other.to_string()),
    }
}

fn format_registry_error(error: RegistryError) -> String {
    match error {
        RegistryError::AccessDenied => "Недостаточно прав (NeedsElevation)".into(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::HashMap, sync::Mutex};

    struct MockRegistry {
        values: Mutex<HashMap<String, RegistrySnapshot>>,
        elevated: bool,
        fail_write: bool,
        fail_readback: bool,
        fail_next_read: std::sync::Mutex<bool>,
    }

    impl MockRegistry {
        fn new(snapshot: RegistrySnapshot) -> Self {
            let mut values = HashMap::new();
            values.insert("CurrentUser|Software\\Test|Value".into(), snapshot);
            Self {
                values: Mutex::new(values),
                elevated: true,
                fail_write: false,
                fail_readback: false,
                fail_next_read: std::sync::Mutex::new(false),
            }
        }

        fn key(hive: RegistryHive, path: &str, name: &str) -> String {
            format!("{hive:?}|{path}|{name}")
        }
    }

    impl RegistryBackend for MockRegistry {
        fn is_elevated(&self) -> Result<bool, RegistryError> { Ok(self.elevated) }

        fn read_snapshot(&self, hive: RegistryHive, path: &str, name: &str) -> Result<RegistrySnapshot, RegistryError> {
            let mut fail_next = self.fail_next_read.lock().map_err(|_| RegistryError::Other("lock".into()))?;
            if *fail_next {
                *fail_next = false;
                return Err(RegistryError::Other("mock readback failure".into()));
            }
            drop(fail_next);
            let key = Self::key(hive, path, name);
            Ok(self.values.lock().map_err(|_| RegistryError::Other("lock".into()))?
                .get(&key).cloned().unwrap_or(RegistrySnapshot {
                    key_existed: false,
                    existing_ancestors: Vec::new(),
                    value: None,
                }))
        }

        fn write_value(&self, hive: RegistryHive, path: &str, name: &str, value: &RegistryValue) -> Result<(), RegistryError> {
            if self.fail_write { return Err(RegistryError::Other("mock write failure".into())); }
            let key = Self::key(hive, path, name);
            self.values.lock().map_err(|_| RegistryError::Other("lock".into()))?
                .insert(
                    key,
                    RegistrySnapshot {
                        key_existed: true,
                        existing_ancestors: vec!["Software".into(), "Software\\Test".into()],
                        value: Some(value.clone()),
                    },
                );
            if self.fail_readback {
                if let Ok(mut fail_next) = self.fail_next_read.lock() {
                    *fail_next = true;
                }
            }
            Ok(())
        }

        fn restore_snapshot(&self, hive: RegistryHive, path: &str, name: &str, snapshot: &RegistrySnapshot) -> Result<(), RegistryError> {
            let key = Self::key(hive, path, name);
            self.values.lock().map_err(|_| RegistryError::Other("lock".into()))?
                .insert(key, snapshot.clone());
            Ok(())
        }
    }

    #[derive(Default)]
    struct MockStore {
        backup: Mutex<Option<BackupRecord>>,
        fail_history: bool,
    }

    impl OperationStore for MockStore {
        fn load_backup(&self, _: &str) -> Result<Option<BackupRecord>, String> {
            Ok(self.backup.lock().map_err(|_| "lock".to_string())?.clone())
        }
        fn save_backup(&self, record: &BackupRecord) -> Result<(), String> {
            let mut backup = self.backup.lock().map_err(|_| "lock".to_string())?;
            if backup.is_some() { return Err("backup already exists".into()); }
            *backup = Some(record.clone());
            Ok(())
        }
        fn remove_backup(&self, _: &str) -> Result<(), String> {
            *self.backup.lock().map_err(|_| "lock".to_string())? = None;
            Ok(())
        }
        fn append_history(&self, _: &HistoryEntry) -> Result<(), String> {
            if self.fail_history { Err("mock journal failure".into()) } else { Ok(()) }
        }
    }

    fn sample_tweak() -> Tweak {
        Tweak {
            id: "unit-test",
            name: "Test tweak",
            description: "Test",
            details: "Test",
            category: model::Category::System,
            risk: model::Risk::Low,
            hive: RegistryHive::CurrentUser,
            key_path: "Software\\Test",
            value_name: "Value",
            value_type: ValueType::Dword,
            enabled_data: "1",
            evidence: model::Evidence::Reasoned,
            evidence_note: "Test",
            warning: None,
            requires_reboot: false,
        }
    }

    fn original() -> RegistrySnapshot {
        RegistrySnapshot {
            key_existed: true,
            existing_ancestors: vec!["Software".into(), "Software\\Test".into()],
            value: Some(RegistryValue { kind: REG_DWORD, bytes: 0_u32.to_le_bytes().to_vec() }),
        }
    }

    #[test]
    fn apply_is_idempotent_and_does_not_replace_backup() {
        let tweak = sample_tweak();
        let registry = MockRegistry::new(original());
        let store = MockStore::default();
        apply_with(&tweak, &registry, &store).unwrap();
        let backup = store.load_backup(tweak.id).unwrap();
        apply_with(&tweak, &registry, &store).unwrap();
        assert_eq!(store.load_backup(tweak.id).unwrap(), backup);
    }

    #[test]
    fn hklm_operation_requires_elevation_before_registry_access() {
        let mut tweak = sample_tweak();
        tweak.hive = RegistryHive::LocalMachine;
        let registry = MockRegistry {
            elevated: false,
            ..MockRegistry::new(original())
        };
        let store = MockStore::default();

        assert!(matches!(
            apply_with(&tweak, &registry, &store),
            Err(TweakError::NeedsElevation)
        ));
        assert!(store.load_backup(tweak.id).unwrap().is_none());
    }

    #[test]
    fn absent_value_inside_existing_key_is_restored_as_absent() {
        let tweak = sample_tweak();
        let initial = RegistrySnapshot {
            key_existed: true,
            existing_ancestors: vec!["Software".into(), "Software\\Test".into()],
            value: None,
        };
        let registry = MockRegistry::new(initial.clone());
        let store = MockStore::default();

        apply_with(&tweak, &registry, &store).unwrap();
        revert_with(&tweak, &registry, &store).unwrap();

        assert_eq!(
            registry.read_snapshot(tweak.hive, tweak.key_path, tweak.value_name).unwrap(),
            initial
        );
    }

    #[test]
    fn failed_write_restores_exact_original_snapshot() {
        let tweak = sample_tweak();
        let registry = MockRegistry { fail_write: true, ..MockRegistry::new(original()) };
        let store = MockStore::default();
        assert!(apply_with(&tweak, &registry, &store).is_err());
        assert_eq!(registry.read_snapshot(tweak.hive, tweak.key_path, tweak.value_name).unwrap(), original());
        assert!(store.load_backup(tweak.id).unwrap().is_none());
    }

    #[test]
    fn readback_failure_rolls_back_the_registry_change() {
        let tweak = sample_tweak();
        let registry = MockRegistry {
            fail_readback: true,
            ..MockRegistry::new(original())
        };
        let store = MockStore::default();
        assert!(apply_with(&tweak, &registry, &store).is_err());
        assert_eq!(
            registry.read_snapshot(tweak.hive, tweak.key_path, tweak.value_name).unwrap(),
            original()
        );
        assert!(store.load_backup(tweak.id).unwrap().is_none());
    }

    #[test]
    fn journal_failure_rolls_back_the_registry_change() {
        let tweak = sample_tweak();
        let registry = MockRegistry::new(original());
        let store = MockStore { fail_history: true, ..MockStore::default() };
        assert!(apply_with(&tweak, &registry, &store).is_err());
        assert_eq!(registry.read_snapshot(tweak.hive, tweak.key_path, tweak.value_name).unwrap(), original());
        assert!(store.load_backup(tweak.id).unwrap().is_none());
    }

    #[test]
    fn inspection_reports_drifted_state_without_a_backup() {
        let tweak = sample_tweak();
        let registry = MockRegistry::new(RegistrySnapshot {
            key_existed: true,
            existing_ancestors: vec!["Software".into(), "Software\\Test".into()],
            value: Some(RegistryValue { kind: REG_DWORD, bytes: 1_u32.to_le_bytes().to_vec() }),
        });
        let store = MockStore::default();
        assert_eq!(inspect_state_with(&tweak, &registry, &store).unwrap(), TweakState::Drifted);
    }

    #[test]
    fn missing_key_state_is_kept_in_the_backup_and_restore() {
        let tweak = sample_tweak();
        let registry = MockRegistry::new(RegistrySnapshot {
            key_existed: false,
            existing_ancestors: vec!["Software".into()],
            value: None,
        });
        let store = MockStore::default();
        apply_with(&tweak, &registry, &store).unwrap();
        assert!(!store.load_backup(tweak.id).unwrap().unwrap().key_existed);
        revert_with(&tweak, &registry, &store).unwrap();
        assert_eq!(registry.read_snapshot(tweak.hive, tweak.key_path, tweak.value_name).unwrap(),
            RegistrySnapshot { key_existed: false, existing_ancestors: vec!["Software".into()], value: None });
    }
}
