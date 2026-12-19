use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf, thread, time::Duration};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MeasurementProfile {
    pub name: &'static str,
    pub duration_seconds: u64,
}

pub const PROFILES: [MeasurementProfile; 3] = [
    MeasurementProfile { name: "Быстрый · 15 секунд", duration_seconds: 15 },
    MeasurementProfile { name: "Стандартный · 30 секунд", duration_seconds: 30 },
    MeasurementProfile { name: "Подробный · 60 секунд", duration_seconds: 60 },
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MeasurementSample {
    pub elapsed_seconds: u64,
    pub cpu_percent: f32,
    pub memory_used_bytes: u64,
    pub memory_total_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MeasurementSession {
    pub id: String,
    pub label: String,
    pub profile_name: String,
    pub started_at: String,
    pub duration_seconds: u64,
    pub samples: Vec<MeasurementSample>,
    pub average_cpu_percent: f32,
    pub peak_cpu_percent: f32,
    pub average_memory_percent: f32,
    pub peak_memory_percent: f32,
}

#[derive(Debug, thiserror::Error)]
pub enum MeasurementError {
    #[error("Не удалось получить каталог данных приложения")]
    NoDataDirectory,
    #[error("Ошибка чтения/записи измерений: {0}")]
    Io(#[from] std::io::Error),
    #[error("Ошибка формата измерений: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Профиль измерения имеет некорректную длительность")]
    InvalidProfile,
    #[error("Измерение не собрало ни одного образца")]
    EmptySession,
}

fn sessions_path() -> Result<PathBuf, MeasurementError> {
    let dir = crate::persistence::data_dir()
        .map_err(|_| MeasurementError::NoDataDirectory)?;
    Ok(dir.join("measurements.json"))
}

pub fn load_sessions() -> Result<Vec<MeasurementSession>, MeasurementError> {
    let path = sessions_path()?;
    match fs::read(path) {
        Ok(contents) => Ok(serde_json::from_slice(&contents)?),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(MeasurementError::Io(error)),
    }
}

pub fn save_session(session: &MeasurementSession) -> Result<(), MeasurementError> {
    let mut sessions = load_sessions()?;
    sessions.push(session.clone());
    if sessions.len() > 100 {
        let remove_count = sessions.len() - 100;
        sessions.drain(0..remove_count);
    }
    let bytes = serde_json::to_vec_pretty(&sessions)?;
    let path = sessions_path()?;
    crate::persistence::atomic_write_replace(&path, &bytes)
        .map_err(|error| MeasurementError::Io(std::io::Error::other(error.to_string())))
}

pub fn capture(
    profile: MeasurementProfile,
    label: String,
) -> Result<MeasurementSession, MeasurementError> {
    if !(1..=600).contains(&profile.duration_seconds) {
        return Err(MeasurementError::InvalidProfile);
    }

    let mut system = sysinfo::System::new();
    system.refresh_memory();
    system.refresh_cpu_usage();
    thread::sleep(Duration::from_secs(1));

    let started_at = Utc::now();
    let mut samples = Vec::with_capacity(profile.duration_seconds as usize);
    for elapsed_seconds in 1..=profile.duration_seconds {
        system.refresh_cpu_usage();
        system.refresh_memory();
        let cpus = system.cpus();
        let cpu_percent = if cpus.is_empty() {
            0.0
        } else {
            cpus.iter().map(|cpu| cpu.cpu_usage()).sum::<f32>() / cpus.len() as f32
        };
        let memory_total_bytes = system.total_memory();
        samples.push(MeasurementSample {
            elapsed_seconds,
            cpu_percent: cpu_percent.clamp(0.0, 100.0),
            memory_used_bytes: system.used_memory(),
            memory_total_bytes,
        });
        if elapsed_seconds < profile.duration_seconds {
            thread::sleep(Duration::from_secs(1));
        }
    }

    if samples.is_empty() {
        return Err(MeasurementError::EmptySession);
    }

    let average_cpu_percent =
        samples.iter().map(|sample| sample.cpu_percent).sum::<f32>() / samples.len() as f32;
    let peak_cpu_percent = samples
        .iter()
        .map(|sample| sample.cpu_percent)
        .fold(0.0_f32, f32::max);
    let memory_percentages = samples
        .iter()
        .filter_map(|sample| {
            (sample.memory_total_bytes > 0).then_some(
                sample.memory_used_bytes as f32 / sample.memory_total_bytes as f32 * 100.0,
            )
        })
        .collect::<Vec<_>>();
    let average_memory_percent = if memory_percentages.is_empty() {
        0.0
    } else {
        memory_percentages.iter().sum::<f32>() / memory_percentages.len() as f32
    };
    let peak_memory_percent = memory_percentages.iter().copied().fold(0.0_f32, f32::max);

    Ok(MeasurementSession {
        id: format!("measurement-{}", started_at.timestamp_millis()),
        label: label.trim().chars().take(80).collect(),
        profile_name: profile.name.to_string(),
        started_at: started_at.to_rfc3339(),
        duration_seconds: profile.duration_seconds,
        samples,
        average_cpu_percent,
        peak_cpu_percent,
        average_memory_percent,
        peak_memory_percent,
    })
}

#[cfg(test)]
mod tests {
    use super::{MeasurementSample, MeasurementSession};

    #[test]
    fn measurement_session_round_trips_through_json() {
        let session = MeasurementSession {
            id: "measurement-test".into(),
            label: "До изменения".into(),
            profile_name: "Быстрый".into(),
            started_at: "2026-01-01T00:00:00Z".into(),
            duration_seconds: 1,
            samples: vec![MeasurementSample {
                elapsed_seconds: 1,
                cpu_percent: 12.5,
                memory_used_bytes: 1024,
                memory_total_bytes: 2048,
            }],
            average_cpu_percent: 12.5,
            peak_cpu_percent: 12.5,
            average_memory_percent: 50.0,
            peak_memory_percent: 50.0,
        };
        let encoded = serde_json::to_vec(&session).expect("session should serialize");
        let decoded: MeasurementSession =
            serde_json::from_slice(&encoded).expect("session should deserialize");
        assert_eq!(decoded, session);
    }
}
