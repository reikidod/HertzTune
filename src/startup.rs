use std::{env, fs, path::PathBuf};
#[cfg(windows)]
use std::{process::Command, time::{SystemTime, UNIX_EPOCH}};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupScope {
    CurrentUser,
    AllUsers,
    AllUsers32,
    CurrentUserFolder,
    AllUsersFolder,
}

impl StartupScope {
    pub fn label(self) -> &'static str {
        match self {
            Self::CurrentUser => "Текущий пользователь",
            Self::AllUsers => "Все пользователи",
            Self::AllUsers32 => "Все пользователи · 32-bit",
            Self::CurrentUserFolder => "Папка автозагрузки пользователя",
            Self::AllUsersFolder => "Общая папка автозагрузки",
        }
    }

    fn is_folder(self) -> bool {
        matches!(self, Self::CurrentUserFolder | Self::AllUsersFolder)
    }
}

#[derive(Debug, Clone)]
pub struct StartupEntry {
    pub scope: StartupScope,
    pub name: String,
    pub command: String,
    pub enabled: bool,
}

#[derive(Debug, Clone)]
pub struct StartupFolderEntry {
    pub scope: StartupScope,
    pub name: String,
    pub path: PathBuf,
    pub enabled: bool,
}

#[derive(Debug, Clone)]
pub struct ScheduledTaskEntry {
    pub name: String,
    pub status: String,
}

#[derive(Debug, Default)]
pub struct StartupInventory {
    pub registry: Vec<StartupEntry>,
    pub folders: Vec<StartupFolderEntry>,
    pub scheduled_tasks: Vec<ScheduledTaskEntry>,
}

pub fn scan_startup_items() -> Result<Vec<StartupEntry>, String> {
    #[cfg(windows)]
    {
        let mut entries = registry_backend::scan()?;
        for folder in scan_startup_folders()? {
            entries.push(StartupEntry {
                scope: folder.scope,
                name: folder.name,
                command: folder.path.to_string_lossy().into_owned(),
                enabled: folder.enabled,
            });
        }
        entries.sort_by_key(|entry| (entry.scope as u8, entry.name.to_lowercase()));
        Ok(entries)
    }
    #[cfg(not(windows))]
    {
        Err("Управление автозагрузкой доступно только в Windows.".into())
    }
}

/// Read-only inventory of Startup folders and scheduled tasks.
/// The task scheduler is queried locally; no network access is performed.
pub fn scan_startup_inventory() -> Result<StartupInventory, String> {
    let all_items = scan_startup_items()?;
    Ok(StartupInventory {
        registry: all_items.iter().filter(|entry| !entry.scope.is_folder()).cloned().collect(),
        folders: scan_startup_folders()?,
        scheduled_tasks: scan_scheduled_tasks_readonly()?,
    })
}

pub fn scan_startup_folders() -> Result<Vec<StartupFolderEntry>, String> {
    let mut locations = Vec::new();
    if let Some(app_data) = env::var_os("APPDATA") {
        locations.push((
            StartupScope::CurrentUserFolder,
            PathBuf::from(app_data).join(r"Microsoft\Windows\Start Menu\Programs\Startup"),
        ));
    }
    if let Some(program_data) = env::var_os("PROGRAMDATA") {
        locations.push((
            StartupScope::AllUsersFolder,
            PathBuf::from(program_data).join(r"Microsoft\Windows\Start Menu\Programs\Startup"),
        ));
    }

    let mut entries = Vec::new();
    for (scope, root) in locations {
        let metadata = match fs::symlink_metadata(&root) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                return Err(format!("Не удалось прочитать папку автозагрузки ({}): {error}", scope.label()));
            }
        };
        if metadata.file_type().is_symlink() || !metadata.is_dir() {
            continue;
        }

        for result in fs::read_dir(&root)
            .map_err(|error| format!("Не удалось перечислить папку автозагрузки: {error}"))?
        {
            let item = result.map_err(|error| format!("Не удалось прочитать запись Startup: {error}"))?;
            let metadata = fs::symlink_metadata(item.path())
                .map_err(|error| format!("Не удалось проверить запись Startup: {error}"))?;
            if metadata.file_type().is_symlink() || !metadata.is_file() {
                continue;
            }

            let name = item.file_name().to_string_lossy().into_owned();
            let path = item.path();
            let enabled = startup_folder_enabled(scope, &name)?;
            entries.push(StartupFolderEntry {
                scope,
                name,
                path,
                enabled,
            });
        }
    }

    entries.sort_by_key(|entry| entry.name.to_lowercase());
    Ok(entries)
}

pub fn scan_scheduled_tasks_readonly() -> Result<Vec<ScheduledTaskEntry>, String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;

        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let output = Command::new("schtasks.exe")
            .args(["/Query", "/FO", "CSV", "/V"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|error| format!("Не удалось запросить список плановых задач: {error}"))?;
        if !output.status.success() {
            return Err(format!(
                "Планировщик задач вернул код {}",
                output.status.code().unwrap_or(-1)
            ));
        }

        let text = String::from_utf8_lossy(&output.stdout);
        let mut rows = text.lines();
        let header = rows.next().ok_or_else(|| "Планировщик не вернул заголовок CSV".to_string())?;
        let headers = parse_csv_row(header);
        let name_index = headers
            .iter()
            .position(|field| field.eq_ignore_ascii_case("TaskName"))
            .unwrap_or(1);
        let status_index = headers
            .iter()
            .position(|field| field.eq_ignore_ascii_case("Status"))
            .unwrap_or(3);

        let mut tasks = Vec::new();
        for row in rows {
            let fields = parse_csv_row(row);
            let Some(name) = fields.get(name_index) else {
                continue;
            };
            if name.trim().is_empty() {
                continue;
            }
            tasks.push(ScheduledTaskEntry {
                name: name.clone(),
                status: fields.get(status_index).cloned().unwrap_or_default(),
            });
        }
        tasks.sort_by_key(|task| task.name.to_lowercase());
        Ok(tasks)
    }
    #[cfg(not(windows))]
    {
        Ok(Vec::new())
    }
}

fn parse_csv_row(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut characters = line.chars().peekable();

    while let Some(character) = characters.next() {
        match character {
            '"' if quoted && characters.peek() == Some(&'"') => {
                current.push('"');
                let _ = characters.next();
            }
            '"' => quoted = !quoted,
            ',' if !quoted => fields.push(std::mem::take(&mut current)),
            _ => current.push(character),
        }
    }
    fields.push(current);
    fields
}

pub fn set_startup_item_enabled(entry: &StartupEntry, enabled: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        let requires_elevation = matches!(
            entry.scope,
            StartupScope::AllUsers | StartupScope::AllUsers32 | StartupScope::AllUsersFolder
        );
        if requires_elevation
            && !crate::system_info::is_elevated().map_err(|error| error.to_string())?
        {
            return Err("NeedsElevation: для изменения общей автозагрузки необходимы права администратора".into());
        }

        if entry.scope.is_folder() {
            let current = scan_startup_folders()?;
            let still_exists = current.iter().any(|candidate| {
                candidate.scope == entry.scope
                    && candidate.name.eq_ignore_ascii_case(&entry.name)
                    && candidate.path.to_string_lossy() == entry.command
            });
            if !still_exists {
                return Err("Запись папки Startup изменилась или удалена. Обновите список.".into());
            }
            return set_startup_folder_enabled(entry.scope, &entry.name, enabled);
        }

        registry_backend::set_enabled(entry, enabled)
    }
    #[cfg(not(windows))]
    {
        let _ = (entry, enabled);
        Err("Управление автозагрузкой доступно только в Windows.".into())
    }
}

#[cfg(windows)]
fn startup_folder_enabled(scope: StartupScope, name: &str) -> Result<bool, String> {
    use winreg::{
        enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ},
        RegKey,
    };
    let (root, path) = match scope {
        StartupScope::CurrentUserFolder => (
            RegKey::predef(HKEY_CURRENT_USER),
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\StartupFolder",
        ),
        StartupScope::AllUsersFolder => (
            RegKey::predef(HKEY_LOCAL_MACHINE),
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\StartupFolder",
        ),
        _ => return Ok(true),
    };

    let key = match root.open_subkey_with_flags(path, KEY_READ) {
        Ok(key) => key,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(true),
        Err(error) => return Err(format!("Не удалось прочитать StartupApproved: {error}")),
    };
    let data = match key.get_raw_value(name) {
        Ok(data) => data,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(true),
        Err(error) => return Err(format!("Не удалось прочитать статус StartupApproved: {error}")),
    };
    Ok(data.bytes.first().map(|state| *state & 1 == 0).unwrap_or(true))
}

#[cfg(not(windows))]
fn startup_folder_enabled(_: StartupScope, _: &str) -> Result<bool, String> {
    Ok(true)
}

#[cfg(windows)]
fn set_startup_folder_enabled(scope: StartupScope, name: &str, enabled: bool) -> Result<(), String> {
    use winreg::{
        enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RegType},
        reg_value::RegValue,
        RegKey,
    };
    let root = match scope {
        StartupScope::CurrentUserFolder => RegKey::predef(HKEY_CURRENT_USER),
        StartupScope::AllUsersFolder => RegKey::predef(HKEY_LOCAL_MACHINE),
        _ => return Err("Недопустимая область папки автозагрузки.".into()),
    };
    let path = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\StartupFolder";
    let key = root
        .create_subkey(path)
        .map_err(|error| format!("Не удалось открыть StartupApproved для папки: {error}"))?
        .0;

    let mut bytes = vec![0_u8; 12];
    bytes[0] = if enabled { 0x02 } else { 0x03 };
    if !enabled {
        let unix_seconds = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let windows_filetime = unix_seconds
            .saturating_add(11_644_473_600)
            .saturating_mul(10_000_000);
        bytes[4..12].copy_from_slice(&windows_filetime.to_le_bytes());
    }
    key.set_raw_value(
        name,
        &RegValue {
            vtype: RegType::REG_BINARY,
            bytes: bytes.into(),
        },
    )
    .map_err(|error| format!("Не удалось изменить StartupApproved папки: {error}"))
}

#[cfg(not(windows))]
fn set_startup_folder_enabled(_: StartupScope, _: &str, _: bool) -> Result<(), String> {
    Err("Управление папками автозагрузки доступно только в Windows.".into())
}

#[cfg(windows)]
mod registry_backend {
    use super::{StartupEntry, StartupScope};
    use std::time::{SystemTime, UNIX_EPOCH};
    use winreg::{
        enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, RegType},
        reg_value::RegValue,
        RegKey,
    };

    const RUN_KEY: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run";
    const APPROVED_KEY: &str =
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
    const RUN_32_KEY: &str = r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Run";
    const APPROVED_32_KEY: &str =
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run32";

    fn mapping(scope: StartupScope) -> Result<(RegKey, &'static str, &'static str), String> {
        match scope {
            StartupScope::CurrentUser => Ok((
                RegKey::predef(HKEY_CURRENT_USER),
                RUN_KEY,
                APPROVED_KEY,
            )),
            StartupScope::AllUsers => Ok((
                RegKey::predef(HKEY_LOCAL_MACHINE),
                RUN_KEY,
                APPROVED_KEY,
            )),
            StartupScope::AllUsers32 => Ok((
                RegKey::predef(HKEY_LOCAL_MACHINE),
                RUN_32_KEY,
                APPROVED_32_KEY,
            )),
            StartupScope::CurrentUserFolder | StartupScope::AllUsersFolder => {
                Err("Запись не относится к разделу Run.".into())
            }
        }
    }

    pub fn scan() -> Result<Vec<StartupEntry>, String> {
        let mut entries = Vec::new();
        for scope in [
            StartupScope::CurrentUser,
            StartupScope::AllUsers,
            StartupScope::AllUsers32,
        ] {
            let (root, run_path, approved_path) = mapping(scope)?;
            let run = match root.open_subkey_with_flags(run_path, KEY_READ) {
                Ok(key) => key,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                Err(error) => {
                    return Err(format!(
                        "Не удалось прочитать автозагрузку ({}): {error}",
                        scope.label()
                    ));
                }
            };
            let approved = match root.open_subkey_with_flags(approved_path, KEY_READ) {
                Ok(key) => Some(key),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
                Err(error) => {
                    return Err(format!(
                        "Не удалось прочитать состояние автозагрузки ({}): {error}",
                        scope.label()
                    ));
                }
            };

            for value in run.enum_values() {
                let (name, _) = value.map_err(|error| {
                    format!(
                        "Не удалось прочитать запись автозагрузки ({}): {error}",
                        scope.label()
                    )
                })?;
                if name.is_empty() {
                    continue;
                }
                let command = match run.get_value::<String, _>(&name) {
                    Ok(command) if !command.trim().is_empty() => command,
                    _ => continue,
                };
                let enabled = approved
                    .as_ref()
                    .and_then(|key| key.get_raw_value(&name).ok())
                    .and_then(|value| value.bytes.first().copied())
                    .map(|state| state & 1 == 0)
                    .unwrap_or(true);

                entries.push(StartupEntry {
                    scope,
                    name,
                    command,
                    enabled,
                });
            }
        }

        entries.sort_by_key(|entry| entry.name.to_lowercase());
        Ok(entries)
    }

    pub fn set_enabled(entry: &StartupEntry, enabled: bool) -> Result<(), String> {
        let current = scan()?;
        let exists = current.iter().any(|candidate| {
            candidate.scope == entry.scope
                && candidate.name.eq_ignore_ascii_case(&entry.name)
                && candidate.command == entry.command
        });
        if !exists {
            return Err("Запись автозагрузки изменилась или уже удалена. Обновите список.".into());
        }

        let (root, _, approved_path) = mapping(entry.scope)?;
        let key = root
            .create_subkey(approved_path)
            .map_err(|error| format!("Не удалось открыть StartupApproved: {error}"))?
            .0;

        let mut bytes = vec![0_u8; 12];
        bytes[0] = if enabled { 0x02 } else { 0x03 };
        if !enabled {
            let unix_seconds = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            let windows_filetime = unix_seconds
                .saturating_add(11_644_473_600)
                .saturating_mul(10_000_000);
            bytes[4..12].copy_from_slice(&windows_filetime.to_le_bytes());
        }

        let raw = RegValue {
            vtype: RegType::REG_BINARY,
            bytes: bytes.into(),
        };
        key.set_raw_value(&entry.name, &raw)
            .map_err(|error| format!("Не удалось изменить состояние автозагрузки: {error}"))
    }
}

#[cfg(test)]
mod tests {
    use super::parse_csv_row;

    #[test]
    fn scheduled_task_csv_handles_quoted_commas_and_quotes() {
        assert_eq!(
            parse_csv_row(r#""\\HOST","\\My Task","Ready","Running","author, with comma""#),
            vec!["\\\\HOST", "\\\\My Task", "Ready", "Running", "author, with comma"]
        );
    }
}
