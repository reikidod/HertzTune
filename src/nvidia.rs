use std::{path::{Path, PathBuf}, process::{Command, Stdio}};

#[derive(Debug, Clone, Default)]
pub struct GpuStatus {
    pub detected: bool,
    pub name: String,
    pub driver_version: String,
    pub memory_total: String,
    pub message: String,
    pub nvidia_smi: Option<PathBuf>,
}

pub fn detect() -> GpuStatus {
    let exe = find_nvidia_smi();
    let Some(exe) = exe else {
        return GpuStatus { message: "nvidia-smi не найден. Проверьте установку драйвера NVIDIA.".into(), ..Default::default() };
    };
    match Command::new(&exe).args(["--query-gpu=name,driver_version,memory.total", "--format=csv,noheader"]).stdout(Stdio::piped()).stderr(Stdio::piped()).output() {
        Ok(out) if out.status.success() => {
            let line = String::from_utf8_lossy(&out.stdout);
            let mut fields = line.lines().next().unwrap_or("").splitn(3, ',').map(str::trim);
            let name = fields.next().unwrap_or("").to_string();
            let driver_version = fields.next().unwrap_or("").to_string();
            let memory_total = fields.next().unwrap_or("").to_string();
            let detected = !name.is_empty();
            GpuStatus { detected, name, driver_version, memory_total, message: if detected { "GPU обнаружен через nvidia-smi.".into() } else { "NVIDIA GPU не обнаружен.".into() }, nvidia_smi: Some(exe) }
        }
        Ok(out) => GpuStatus { message: format!("nvidia-smi: {}", String::from_utf8_lossy(&out.stderr).trim()), nvidia_smi: Some(exe), ..Default::default() },
        Err(error) => GpuStatus { message: format!("Не удалось запустить nvidia-smi: {error}"), nvidia_smi: Some(exe), ..Default::default() },
    }
}

fn find_nvidia_smi() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            let candidate = dir.join(if cfg!(windows) { "nvidia-smi.exe" } else { "nvidia-smi" });
            if candidate.is_file() { return Some(candidate); }
        }
    }
    #[cfg(windows)]
    for root in [std::env::var_os("ProgramW6432"), std::env::var_os("ProgramFiles")].into_iter().flatten() {
        let candidate = PathBuf::from(root).join("NVIDIA Corporation").join("NVSMI").join("nvidia-smi.exe");
        if candidate.is_file() { return Some(candidate); }
    }
    None
}

pub fn launch_profile_inspector(path: &str) -> Result<(), String> {
    let path = Path::new(path.trim());
    if !path.is_file() { return Err("Укажите существующий EXE-файл NVIDIA Profile Inspector.".into()); }
    let name = path.file_name().and_then(|v| v.to_str()).unwrap_or("").to_ascii_lowercase();
    if !(name.contains("nvidia") && name.contains("profile") && name.contains("inspector")) {
        return Err("Выберите исполняемый файл NVIDIA Profile Inspector.".into());
    }
    Command::new(path).spawn().map(|_| ()).map_err(|e| format!("Не удалось запустить Profile Inspector: {e}"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn rejects_missing_inspector_path() {
        assert!(super::launch_profile_inspector("Z:\\missing\\nvidiaProfileInspector.exe").is_err());
    }
}
