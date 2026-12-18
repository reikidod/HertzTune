use crate::model::RegistryHive;
use thiserror::Error;

pub const REG_SZ: u32 = 1;
pub const REG_DWORD: u32 = 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistryValue {
    pub kind: u32,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistrySnapshot {
    /// Whether the key existed before the operation. This is separate from value presence.
    pub key_existed: bool,
    /// Existing path prefixes at snapshot time, from the first child below the hive.
    /// This lets rollback remove only keys created by this operation.
    pub existing_ancestors: Vec<String>,
    /// None means the value itself did not exist.
    pub value: Option<RegistryValue>,
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum RegistryError {
    #[error("Необходимы права администратора для изменения HKLM (NeedsElevation)")]
    AccessDenied,
    #[error("Раздел или значение реестра не найдено")]
    NotFound,
    #[error("Конфликт при восстановлении ключа: в нём появились сторонние данные")]
    RestoreConflict,
    #[error("Реестр недоступен: {0}")]
    Other(String),
    #[cfg(not(windows))]
    #[error("Реестр Windows недоступен на этой платформе")]
    Unsupported,
}

pub trait RegistryBackend {
    fn is_elevated(&self) -> Result<bool, RegistryError>;
    fn read_snapshot(
        &self,
        hive: RegistryHive,
        key_path: &str,
        value_name: &str,
    ) -> Result<RegistrySnapshot, RegistryError>;
    fn write_value(
        &self,
        hive: RegistryHive,
        key_path: &str,
        value_name: &str,
        value: &RegistryValue,
    ) -> Result<(), RegistryError>;
    fn restore_snapshot(
        &self,
        hive: RegistryHive,
        key_path: &str,
        value_name: &str,
        snapshot: &RegistrySnapshot,
    ) -> Result<(), RegistryError>;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct SystemRegistry;

impl RegistryBackend for SystemRegistry {
    fn is_elevated(&self) -> Result<bool, RegistryError> {
        crate::system_info::is_elevated()
            .map_err(|error| RegistryError::Other(error.to_string()))
    }

    #[cfg(windows)]
    fn read_snapshot(
        &self,
        hive: RegistryHive,
        key_path: &str,
        value_name: &str,
    ) -> Result<RegistrySnapshot, RegistryError> {
        use winreg::enums::KEY_READ;
        let root = registry_root(hive);
        let components = key_path.split('\\').collect::<Vec<_>>();
        let mut existing_ancestors = Vec::new();
        for index in 1..=components.len() {
            let prefix = components[..index].join("\\");
            match root.open_subkey_with_flags(&prefix, KEY_READ) {
                Ok(_) => existing_ancestors.push(prefix),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => break,
                Err(error) => return Err(map_registry_error(error)),
            }
        }

        let key_existed = existing_ancestors.last().is_some_and(|path| path == key_path);
        if !key_existed {
            return Ok(RegistrySnapshot {
                key_existed: false,
                existing_ancestors,
                value: None,
            });
        }

        let key = root
            .open_subkey_with_flags(key_path, KEY_READ)
            .map_err(map_registry_error)?;
        let value = match key.get_raw_value(value_name) {
            Ok(raw) => Some(RegistryValue {
                kind: raw.vtype as u32,
                bytes: raw.bytes.into_owned(),
            }),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => return Err(map_registry_error(error)),
        };
        Ok(RegistrySnapshot {
            key_existed: true,
            existing_ancestors,
            value,
        })
    }

    #[cfg(not(windows))]
    fn read_snapshot(
        &self,
        _: RegistryHive,
        _: &str,
        _: &str,
    ) -> Result<RegistrySnapshot, RegistryError> {
        Err(RegistryError::Unsupported)
    }

    #[cfg(windows)]
    fn write_value(
        &self,
        hive: RegistryHive,
        key_path: &str,
        value_name: &str,
        value: &RegistryValue,
    ) -> Result<(), RegistryError> {
        use winreg::reg_value::RegValue;
        let root = registry_root(hive);
        let key = root
            .create_subkey(key_path)
            .map_err(map_registry_error)?
            .0;
        let raw = RegValue {
            vtype: registry_type(value.kind)?,
            bytes: value.bytes.clone().into(),
        };
        key.set_raw_value(value_name, &raw)
            .map_err(map_registry_error)
    }

    #[cfg(not(windows))]
    fn write_value(
        &self,
        _: RegistryHive,
        _: &str,
        _: &str,
        _: &RegistryValue,
    ) -> Result<(), RegistryError> {
        Err(RegistryError::Unsupported)
    }

    #[cfg(windows)]
    fn restore_snapshot(
        &self,
        hive: RegistryHive,
        key_path: &str,
        value_name: &str,
        snapshot: &RegistrySnapshot,
    ) -> Result<(), RegistryError> {
        use winreg::enums::{KEY_READ, KEY_WRITE};
        let root = registry_root(hive);

        if snapshot.key_existed {
            let key = root
                .open_subkey_with_flags(key_path, KEY_READ | KEY_WRITE)
                .map_err(map_registry_error)?;
            match &snapshot.value {
                Some(value) => {
                    use winreg::reg_value::RegValue;
                    let raw = RegValue {
                        vtype: registry_type(value.kind)?,
                        bytes: value.bytes.clone().into(),
                    };
                    key.set_raw_value(value_name, &raw).map_err(map_registry_error)
                }
                None => match key.delete_value(value_name) {
                    Ok(()) => Ok(()),
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
                    Err(error) => Err(map_registry_error(error)),
                },
            }
        } else {
            match root.open_subkey_with_flags(key_path, KEY_READ | KEY_WRITE) {
                Ok(key) => match key.delete_value(value_name) {
                    Ok(()) => {}
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                    Err(error) => return Err(map_registry_error(error)),
                },
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(map_registry_error(error)),
            }

            let components = key_path.split('\\').collect::<Vec<_>>();
            // Delete from the leaf towards the hive, but only keys absent in the original snapshot.
            for prefix_len in (1..=components.len()).rev() {
                let prefix = components[..prefix_len].join("\\");
                if snapshot.existing_ancestors.iter().any(|existing| existing == &prefix) {
                    continue;
                }

                let (parent_path, leaf) = prefix.rsplit_once('\\').unwrap_or(("", &prefix));
                let parent = if parent_path.is_empty() {
                    registry_root(hive)
                } else {
                    match root.open_subkey_with_flags(parent_path, KEY_READ | KEY_WRITE) {
                        Ok(parent) => parent,
                        Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                        Err(error) => return Err(map_registry_error(error)),
                    }
                };

                match parent.delete_subkey(leaf) {
                    Ok(()) => {}
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                    Err(_) => return Err(RegistryError::RestoreConflict),
                }
            }
            Ok(())
        }
    }

    #[cfg(not(windows))]
    fn restore_snapshot(
        &self,
        _: RegistryHive,
        _: &str,
        _: &str,
        _: &RegistrySnapshot,
    ) -> Result<(), RegistryError> {
        Err(RegistryError::Unsupported)
    }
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

#[cfg(windows)]
fn map_registry_error(error: std::io::Error) -> RegistryError {
    if error.kind() == std::io::ErrorKind::PermissionDenied
        || matches!(error.raw_os_error(), Some(5 | 1314))
    {
        RegistryError::AccessDenied
    } else if error.kind() == std::io::ErrorKind::NotFound {
        RegistryError::NotFound
    } else {
        RegistryError::Other(error.to_string())
    }
}

#[cfg(windows)]
fn registry_type(kind: u32) -> Result<winreg::enums::RegType, RegistryError> {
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
        _ => Err(RegistryError::Other(format!(
            "Неизвестный тип значения реестра: {kind}"
        ))),
    }
}
