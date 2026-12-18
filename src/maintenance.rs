#[allow(unused_imports)]
pub use crate::cleanup::{
    format_bytes, CleanupError, CleanupProgress, CleanupReport, CleanupTask, TempCleaner,
};
#[allow(unused_imports)]
pub use crate::startup::{
    scan_scheduled_tasks_readonly, scan_startup_folders, scan_startup_inventory,
    scan_startup_items, set_startup_item_enabled, ScheduledTaskEntry, StartupEntry,
    StartupFolderEntry, StartupInventory, StartupScope,
};

use thiserror::Error;

#[derive(Debug, Error)]
pub enum RestorePointError {
    #[error("NeedsElevation: для создания точки восстановления необходимы права администратора")]
    NeedsElevation,
    #[error("ProtectionDisabled: защита системы отключена для системного диска")]
    ProtectionDisabled,
    #[error("RateLimited: Windows разрешает создавать не более одной точки восстановления за 24 часа")]
    RateLimited,
    #[error("CommandFailed: Windows не создала точку восстановления (код {code}): {detail}")]
    CommandFailed { code: i32, detail: String },
    #[cfg(not(windows))]
    #[error("Unsupported: создание точки восстановления доступно только в Windows")]
    Unsupported,
}

impl RestorePointError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::NeedsElevation => "NEEDS_ELEVATION",
            Self::ProtectionDisabled => "PROTECTION_DISABLED",
            Self::RateLimited => "RATE_LIMITED",
            Self::CommandFailed { .. } => "COMMAND_FAILED",
            #[cfg(not(windows))]
            Self::Unsupported => "UNSUPPORTED",
        }
    }
}

#[cfg(windows)]
pub fn create_restore_point() -> Result<String, RestorePointError> {
    use std::os::windows::process::CommandExt;

    if !crate::system_info::is_elevated().map_err(|_| RestorePointError::NeedsElevation)? {
        return Err(RestorePointError::NeedsElevation);
    }

    const SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
$systemRestoreKey = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\SystemRestore'
$disableValue = (Get-ItemProperty -LiteralPath $systemRestoreKey -Name DisableSR -ErrorAction SilentlyContinue).DisableSR
if ($disableValue -eq 1) {
    Write-Output 'HERTZTUNE_ERROR:PROTECTION_DISABLED'
    exit 21
}
try {
    $latest = Get-ComputerRestorePoint | Sort-Object SequenceNumber -Descending | Select-Object -First 1
    if ($null -ne $latest) {
        $lastCreated = [System.Management.ManagementDateTimeConverter]::ToDateTime($latest.CreationTime)
        if (((Get-Date).ToUniversalTime() - $lastCreated.ToUniversalTime()) -lt [TimeSpan]::FromHours(24)) {
            Write-Output 'HERTZTUNE_ERROR:RATE_LIMITED'
            exit 22
        }
    }
} catch {
    if ($_.Exception.Message -match 'disabled|отключ') {
        Write-Output 'HERTZTUNE_ERROR:PROTECTION_DISABLED'
        exit 21
    }
}
$description = 'HertzTune-' + (Get-Date -Format 'yyyyMMdd-HHmmss')
try {
    Checkpoint-Computer -Description $description -RestorePointType 'MODIFY_SETTINGS'
    $point = Get-ComputerRestorePoint | Where-Object { $_.Description -eq $description } | Select-Object -First 1
    if ($null -eq $point) { throw 'Restore point was not found after creation.' }
    Write-Output ('HERTZTUNE_OK:' + $point.SequenceNumber)
    exit 0
} catch {
    $message = $_.Exception.Message
    if ($message -match 'disabled|отключ|System Restore is disabled') {
        Write-Output 'HERTZTUNE_ERROR:PROTECTION_DISABLED'
        exit 21
    }
    if ($message -match '24 hour|24 час|once every|frequency|already been created') {
        Write-Output 'HERTZTUNE_ERROR:RATE_LIMITED'
        exit 22
    }
    Write-Output ('HERTZTUNE_ERROR:COMMAND_FAILED:' + $message)
    exit 23
}
"#;

    let output = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", SCRIPT])
        .creation_flags(0x0800_0000)
        .output()
        .map_err(|error| RestorePointError::CommandFailed {
            code: -1,
            detail: error.to_string(),
        })?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    let detail = stdout.trim();
    if detail.contains("HERTZTUNE_ERROR:PROTECTION_DISABLED") {
        return Err(RestorePointError::ProtectionDisabled);
    }
    if detail.contains("HERTZTUNE_ERROR:RATE_LIMITED") {
        return Err(RestorePointError::RateLimited);
    }
    if let Some(message) = detail.split_once("HERTZTUNE_ERROR:COMMAND_FAILED:").map(|(_, m)| m) {
        return Err(RestorePointError::CommandFailed {
            code: output.status.code().unwrap_or(-1),
            detail: message.trim().to_string(),
        });
    }
    if output.status.success() {
        if let Some((_, id)) = detail.split_once("HERTZTUNE_OK:") {
            return Ok(format!("Точка восстановления создана (ID {}).", id.trim()));
        }
    }

    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    Err(RestorePointError::CommandFailed {
        code: output.status.code().unwrap_or(-1),
        detail: if stderr.is_empty() {
            detail.to_string()
        } else {
            stderr
        },
    })
}

#[cfg(not(windows))]
pub fn create_restore_point() -> Result<String, RestorePointError> {
    Err(RestorePointError::Unsupported)
}

#[cfg(test)]
mod tests {
    use super::RestorePointError;

    #[test]
    fn restore_point_errors_expose_stable_codes() {
        assert_eq!(RestorePointError::NeedsElevation.code(), "NEEDS_ELEVATION");
        assert_eq!(RestorePointError::ProtectionDisabled.code(), "PROTECTION_DISABLED");
        assert_eq!(RestorePointError::RateLimited.code(), "RATE_LIMITED");
    }
}
