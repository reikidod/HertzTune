use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

#[derive(Debug, Clone, Copy, Default)]
pub struct CleanupReport {
    pub files: usize,
    pub skipped: usize,
    pub bytes: u64,
}

impl CleanupReport {
    pub fn size_label(self) -> String {
        format_bytes(self.bytes)
    }
}

/// Консервативная очистка временных каталогов.
/// Удаляются только файлы старше 24 часов; ссылки и занятые файлы пропускаются.
pub struct TempCleaner {
    roots: Vec<PathBuf>,
    min_age: Duration,
}

impl Default for TempCleaner {
    fn default() -> Self {
        Self::new()
    }
}

impl TempCleaner {
    pub fn new() -> Self {
        let mut roots = vec![std::env::temp_dir()];
        if let Some(windows_dir) = std::env::var_os("WINDIR") {
            roots.push(PathBuf::from(windows_dir).join("Temp"));
        }

        roots.sort();
        roots.dedup();
        Self {
            roots,
            min_age: Duration::from_secs(24 * 60 * 60),
        }
    }

    pub fn scan(&self) -> CleanupReport {
        self.run(false)
    }

    pub fn clean(&self) -> CleanupReport {
        self.run(true)
    }

    fn run(&self, delete: bool) -> CleanupReport {
        let cutoff = SystemTime::now()
            .checked_sub(self.min_age)
            .unwrap_or(std::time::UNIX_EPOCH);
        let mut report = CleanupReport::default();

        for root in &self.roots {
            if is_filesystem_root(root) {
                report.skipped += 1;
                continue;
            }

            let metadata = match fs::symlink_metadata(root) {
                Ok(metadata) => metadata,
                Err(_) => {
                    report.skipped += 1;
                    continue;
                }
            };
            // Не начинаем обход, если сама папка Temp является ссылкой/junction.
            if metadata.file_type().is_symlink() || !metadata.is_dir() {
                report.skipped += 1;
                continue;
            }

            walk_temp(root, root, cutoff, delete, 0, &mut report);
        }

        report
    }
}

fn is_filesystem_root(path: &Path) -> bool {
    path.parent().is_none()
}

fn walk_temp(
    root: &Path,
    directory: &Path,
    cutoff: SystemTime,
    delete: bool,
    depth: usize,
    report: &mut CleanupReport,
) {
    if depth > 48 {
        report.skipped += 1;
        return;
    }

    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(_) => {
            report.skipped += 1;
            return;
        }
    };

    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(_) => {
                report.skipped += 1;
                continue;
            }
        };

        let path = entry.path();
        let file_type = match entry.file_type() {
            Ok(file_type) => file_type,
            Err(_) => {
                report.skipped += 1;
                continue;
            }
        };

        // Не переходим по symlink/junction: очистка не должна выходить за пределы Temp.
        if file_type.is_symlink() {
            report.skipped += 1;
            continue;
        }

        if file_type.is_dir() {
            walk_temp(root, &path, cutoff, delete, depth + 1, report);
            if delete && path.as_path() != root {
                let _ = fs::remove_dir(&path);
            }
            continue;
        }

        if !file_type.is_file() {
            continue;
        }

        let metadata = match entry.metadata() {
            Ok(metadata) => metadata,
            Err(_) => {
                report.skipped += 1;
                continue;
            }
        };
        let modified = match metadata.modified() {
            Ok(modified) => modified,
            Err(_) => {
                report.skipped += 1;
                continue;
            }
        };
        if modified > cutoff {
            report.skipped += 1;
            continue;
        }

        let bytes = metadata.len();
        if delete && fs::remove_file(&path).is_err() {
            report.skipped += 1;
            continue;
        }

        report.files += 1;
        report.bytes = report.bytes.saturating_add(bytes);
    }
}

pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["Б", "КБ", "МБ", "ГБ", "ТБ"];
    if bytes == 0 {
        return "0 Б".into();
    }

    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{value:.0} {}", UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupScope {
    CurrentUser,
    AllUsers,
    AllUsers32,
}

impl StartupScope {
    pub fn label(self) -> &'static str {
        match self {
            Self::CurrentUser => "Текущий пользователь",
            Self::AllUsers => "Все пользователи",
            Self::AllUsers32 => "Все пользователи · 32-bit",
        }
    }
}

#[derive(Debug, Clone)]
pub struct StartupEntry {
    pub scope: StartupScope,
    pub name: String,
    pub command: String,
    pub enabled: bool,
}

#[cfg(windows)]
pub fn scan_startup_items() -> Result<Vec<StartupEntry>, String> {
    startup_registry::scan()
}

#[cfg(not(windows))]
pub fn scan_startup_items() -> Result<Vec<StartupEntry>, String> {
    Err("Управление автозагрузкой доступно только в Windows.".into())
}

#[cfg(windows)]
pub fn set_startup_item_enabled(entry: &StartupEntry, enabled: bool) -> Result<(), String> {
    startup_registry::set_enabled(entry, enabled)
}

#[cfg(not(windows))]
pub fn set_startup_item_enabled(_: &StartupEntry, _: bool) -> Result<(), String> {
    Err("Управление автозагрузкой доступно только в Windows.".into())
}

#[cfg(windows)]
mod startup_registry {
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

    fn mapping(scope: StartupScope) -> (RegKey, &'static str, &'static str) {
        match scope {
            StartupScope::CurrentUser => (
                RegKey::predef(HKEY_CURRENT_USER),
                RUN_KEY,
                APPROVED_KEY,
            ),
            StartupScope::AllUsers => (
                RegKey::predef(HKEY_LOCAL_MACHINE),
                RUN_KEY,
                APPROVED_KEY,
            ),
            StartupScope::AllUsers32 => (
                RegKey::predef(HKEY_LOCAL_MACHINE),
                RUN_32_KEY,
                APPROVED_32_KEY,
            ),
        }
    }

    pub fn scan() -> Result<Vec<StartupEntry>, String> {
        let mut entries = Vec::new();
        for scope in [
            StartupScope::CurrentUser,
            StartupScope::AllUsers,
            StartupScope::AllUsers32,
        ] {
            let (root, run_path, approved_path) = mapping(scope);
            let run = match root.open_subkey_with_flags(run_path, KEY_READ) {
                Ok(key) => key,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                Err(error) => {
                    return Err(format!("Не удалось прочитать автозагрузку ({}): {error}", scope.label()));
                }
            };
            let approved = match root.open_subkey_with_flags(approved_path, KEY_READ) {
                Ok(key) => Some(key),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
                Err(error) => {
                    return Err(format!("Не удалось прочитать состояние автозагрузки ({}): {error}", scope.label()));
                }
            };

            for value in run.enum_values() {
                let (name, _) = value.map_err(|error| {
                    format!("Не удалось прочитать запись автозагрузки ({}): {error}", scope.label())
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
        // Перед записью повторно проверяем, что запись не была заменена другой программой.
        let current = scan()?;
        let exists = current.iter().any(|candidate| {
            candidate.scope == entry.scope
                && candidate.name.eq_ignore_ascii_case(&entry.name)
                && candidate.command == entry.command
        });
        if !exists {
            return Err("Запись автозагрузки изменилась или уже удалена. Обновите список.".into());
        }

        let (root, _, approved_path) = mapping(entry.scope);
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

#[cfg(windows)]
pub fn create_restore_point() -> Result<String, String> {
    use std::os::windows::process::CommandExt;

    let output = std::process::Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "$ErrorActionPreference = 'Stop'; $description = 'HertzTune-' + (Get-Date -Format 'yyyyMMdd-HHmmss'); Checkpoint-Computer -Description $description -RestorePointType 'MODIFY_SETTINGS'; $point = Get-ComputerRestorePoint | Where-Object { $_.Description -eq $description } | Select-Object -First 1; if ($null -eq $point) { throw 'The restore point was not found after creation.' }; Write-Output $point.SequenceNumber",
        ])
        .creation_flags(0x0800_0000)
        .output()
        .map_err(|error| format!("Не удалось запустить Windows PowerShell: {error}"))?;

    if output.status.success() {
        let message = String::from_utf8_lossy(&output.stdout).trim().to_string();
        Ok(if message.is_empty() {
            "Windows завершила создание точки восстановления, но не вернула номер точки.".into()
        } else {
            format!("Точка восстановления создана (ID {}).", message)
        })
    } else {
        let detail = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let detail = if detail.is_empty() {
            String::from_utf8_lossy(&output.stdout).trim().to_string()
        } else {
            detail
        };
        Err(if detail.is_empty() {
            format!("Windows не создала точку восстановления (код {}). Убедитесь, что защита системы включена.", output.status.code().unwrap_or(-1))
        } else {
            format!("Windows не создала точку восстановления: {detail}")
        })
    }
}

#[cfg(not(windows))]
pub fn create_restore_point() -> Result<String, String> {
    Err("Создание точки восстановления доступно только в Windows.".into())
}

#[cfg(test)]
mod tests {
    use super::format_bytes;

    #[test]
    fn formats_sizes_without_overflowing_units() {
        assert_eq!(format_bytes(0), "0 Б");
        assert_eq!(format_bytes(1024), "1.0 КБ");
        assert_eq!(format_bytes(1024 * 1024), "1.0 МБ");
    }
}
