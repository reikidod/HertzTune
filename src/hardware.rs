#[cfg(windows)]
use std::{
    path::PathBuf,
    process::{Command, Stdio},
};

use sysinfo::{Components, CpuRefreshKind, System};

#[derive(Debug, Clone)]
pub struct TemperatureSensor {
    pub label: String,
    pub current_c: f32,
}

#[derive(Debug, Clone)]
pub struct NvidiaGpu {
    pub name: String,
    pub driver_version: String,
    pub memory_total_mb: Option<u64>,
    pub memory_used_mb: Option<u64>,
    pub utilization_percent: Option<f32>,
    pub temperature_c: Option<f32>,
}

#[derive(Debug, Clone)]
pub struct HardwareSnapshot {
    pub cpu_model: String,
    pub cpu_vendor: String,
    pub cpu_arch: String,
    pub logical_cores: usize,
    pub physical_cores: Option<usize>,
    pub cpu_frequency_mhz: Option<u64>,
    pub total_memory_bytes: u64,
    pub available_memory_bytes: u64,
    pub os_name: String,
    pub os_version: String,
    pub sensors: Vec<TemperatureSensor>,
    pub sensor_status: String,
    pub nvidia_gpus: Vec<NvidiaGpu>,
    pub gpu_status: String,
}

pub fn discover() -> HardwareSnapshot {
    let mut system = System::new();
    system.refresh_memory();
    system.refresh_cpu_specifics(CpuRefreshKind::everything());

    let first_cpu = system.cpus().first();
    let cpu_model = first_cpu
        .map(|cpu| cpu.brand().trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "Модель CPU не предоставлена Windows".into());
    let cpu_vendor = first_cpu
        .map(|cpu| cpu.vendor_id().trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "Неизвестный производитель".into());
    let cpu_frequency_mhz = first_cpu
        .map(|cpu| cpu.frequency())
        .filter(|frequency| *frequency > 0);

    let components = Components::new_with_refreshed_list();
    let sensors = components
        .iter()
        .filter_map(|component| {
            let current_c = component.temperature()?;
            if !current_c.is_finite() || !(0.0..=150.0).contains(&current_c) {
                return None;
            }

            Some(TemperatureSensor {
                label: component.label().to_string(),
                current_c,
            })
        })
        .collect::<Vec<_>>();

    let sensor_status = if sensors.is_empty() {
        "Windows не предоставила доступные ACPI/WMI показания температуры. Это не означает, что в системе нет аппаратных датчиков.".into()
    } else {
        format!(
            "Получено системных показаний температуры: {}. На Windows это ACPI/WMI thermal zone, а не обязательно температура ядер CPU или GPU.",
            sensors.len()
        )
    };

    let (nvidia_gpus, gpu_status) = discover_nvidia_gpus();

    HardwareSnapshot {
        cpu_model,
        cpu_vendor,
        cpu_arch: System::cpu_arch(),
        logical_cores: system.cpus().len(),
        physical_cores: System::physical_core_count(),
        cpu_frequency_mhz,
        total_memory_bytes: system.total_memory(),
        available_memory_bytes: system.available_memory(),
        os_name: System::name().unwrap_or_else(|| "Windows".into()),
        os_version: System::os_version().unwrap_or_else(|| "Версия не определена".into()),
        sensors,
        sensor_status,
        nvidia_gpus,
        gpu_status,
    }
}

#[cfg(windows)]
fn discover_nvidia_gpus() -> (Vec<NvidiaGpu>, String) {
    use std::os::windows::process::CommandExt;

    let Some(executable) = find_nvidia_smi() else {
        return (
            Vec::new(),
            "nvidia-smi не найден. Подробные метрики NVIDIA недоступны; AMD/Intel GPU пока не поддерживаются этим сборщиком.".into(),
        );
    };

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let output = Command::new(&executable)
        .args([
            "--query-gpu=name,driver_version,memory.total,memory.used,utilization.gpu,temperature.gpu",
            "--format=csv,noheader,nounits",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output();

    match output {
        Ok(output) if output.status.success() => {
            let stdout = String::from_utf8_lossy(&output.stdout);
            let gpus = parse_nvidia_smi_output(&stdout);
            let status = if gpus.is_empty() {
                "nvidia-smi запущен, но не вернул распознаваемые метрики GPU.".into()
            } else {
                format!("NVIDIA: получены read-only метрики для {} GPU.", gpus.len())
            };
            (gpus, status)
        }
        Ok(output) => {
            let detail = String::from_utf8_lossy(&output.stderr);
            let detail = detail.trim();
            let status = if detail.is_empty() {
                format!(
                    "nvidia-smi завершился с кодом {}.",
                    output.status.code().map(|code| code.to_string()).unwrap_or_else(|| "неизвестно".into())
                )
            } else {
                format!("nvidia-smi: {detail}")
            };
            (Vec::new(), status)
        }
        Err(error) => (
            Vec::new(),
            format!("Не удалось запустить nvidia-smi: {error}"),
        ),
    }
}

#[cfg(not(windows))]
fn discover_nvidia_gpus() -> (Vec<NvidiaGpu>, String) {
    (
        Vec::new(),
        "Подробные метрики NVIDIA доступны только в Windows-версии HertzTune.".into(),
    )
}

#[cfg(windows)]
fn find_nvidia_smi() -> Option<PathBuf> {
    let mut candidates = Vec::new();

    for variable in ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"] {
        if let Some(root) = std::env::var_os(variable) {
            candidates.push(
                PathBuf::from(root)
                    .join("NVIDIA Corporation")
                    .join("NVSMI")
                    .join("nvidia-smi.exe"),
            );
        }
    }

    if let Some(windows_dir) = std::env::var_os("WINDIR") {
        candidates.push(PathBuf::from(windows_dir).join("System32").join("nvidia-smi.exe"));
    }

    candidates.into_iter().find(|candidate| candidate.is_file())
}

pub fn parse_nvidia_smi_output(contents: &str) -> Vec<NvidiaGpu> {
    contents
        .lines()
        .filter_map(|line| {
            let mut fields = line.split(',').map(str::trim);
            let name = fields.next()?.trim_matches('"');
            let driver_version = fields.next()?.trim_matches('"');
            if name.is_empty()
                || name.eq_ignore_ascii_case("n/a")
                || name.eq_ignore_ascii_case("[n/a]")
            {
                return None;
            }

            let memory_total_mb = parse_u64(fields.next()?);
            let memory_used_mb = parse_u64(fields.next()?);
            let utilization_percent = parse_percent(fields.next()?);
            let temperature_c = parse_temperature(fields.next()?);

            Some(NvidiaGpu {
                name: name.to_string(),
                driver_version: driver_version.to_string(),
                memory_total_mb,
                memory_used_mb,
                utilization_percent,
                temperature_c,
            })
        })
        .collect()
}

fn parse_u64(value: &str) -> Option<u64> {
    let value = value.trim();
    if value.eq_ignore_ascii_case("n/a") || value.eq_ignore_ascii_case("[n/a]") {
        return None;
    }
    value.parse().ok()
}

fn parse_percent(value: &str) -> Option<f32> {
    let value = value.trim().trim_end_matches('%').trim();
    let parsed = value.parse::<f32>().ok()?;
    (parsed.is_finite() && (0.0..=100.0).contains(&parsed)).then_some(parsed)
}

fn parse_temperature(value: &str) -> Option<f32> {
    let parsed = value.trim().parse::<f32>().ok()?;
    (parsed.is_finite() && (0.0..=150.0).contains(&parsed)).then_some(parsed)
}

#[cfg(test)]
mod tests {
    use super::parse_nvidia_smi_output;

    #[test]
    fn parses_multiple_nvidia_gpus() {
        let output = "NVIDIA GeForce RTX 5060, 576.52, 8192, 1024, 37, 46\nNVIDIA RTX A2000, 572.83, 6144, 2048, 12, 39";
        let gpus = parse_nvidia_smi_output(output);

        assert_eq!(gpus.len(), 2);
        assert_eq!(gpus[0].name, "NVIDIA GeForce RTX 5060");
        assert_eq!(gpus[0].memory_total_mb, Some(8192));
        assert_eq!(gpus[0].memory_used_mb, Some(1024));
        assert_eq!(gpus[0].utilization_percent, Some(37.0));
        assert_eq!(gpus[0].temperature_c, Some(46.0));
        assert_eq!(gpus[1].driver_version, "572.83");
    }

    #[test]
    fn keeps_unavailable_nvidia_metrics_as_none() {
        let gpus = parse_nvidia_smi_output(
            "NVIDIA GeForce RTX 5060, 576.52, 8192, N/A, N/A, 44",
        );

        assert_eq!(gpus.len(), 1);
        assert_eq!(gpus[0].memory_used_mb, None);
        assert_eq!(gpus[0].utilization_percent, None);
        assert_eq!(gpus[0].temperature_c, Some(44.0));
    }

    #[test]
    fn ignores_rows_without_a_gpu_name() {
        let gpus = parse_nvidia_smi_output("N/A, N/A, N/A, N/A, N/A, N/A");

        assert!(gpus.is_empty());
    }
}
