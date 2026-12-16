use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};
use sysinfo::System;

/// Lightweight system telemetry. Keeps one System instance because CPU usage
/// is calculated from deltas between refreshes.
pub struct SystemMonitor {
    system: System,
    last_refresh: Instant,
    cpu_ready: bool,
    history: VecDeque<(f32, f32)>,
}

impl SystemMonitor {
    pub fn new() -> Self {
        let mut system = System::new();
        system.refresh_memory();
        system.refresh_cpu_usage();
        Self {
            system,
            last_refresh: Instant::now(),
            cpu_ready: false,
            history: VecDeque::with_capacity(60),
        }
    }

    pub fn refresh_if_due(&mut self) {
        if self.last_refresh.elapsed() < Duration::from_secs(1) {
            return;
        }
        self.system.refresh_cpu_usage();
        self.system.refresh_memory();
        self.cpu_ready = true;
        let cpus = self.system.cpus();
        let cpu = if cpus.is_empty() {
            0.0
        } else {
            cpus.iter().map(|core| core.cpu_usage()).sum::<f32>() / cpus.len() as f32 / 100.0
        };
        let total_memory = self.system.total_memory();
        let memory = if total_memory == 0 {
            0.0
        } else {
            self.system.used_memory() as f32 / total_memory as f32
        };
        if self.history.len() == 60 {
            self.history.pop_front();
        }
        self.history
            .push_back((cpu.clamp(0.0, 1.0), memory.clamp(0.0, 1.0)));
        self.last_refresh = Instant::now();
    }

    pub fn cpu_label(&self) -> String {
        if !self.cpu_ready {
            return "—".into();
        }
        let cpus = self.system.cpus();
        if cpus.is_empty() {
            return "N/A".into();
        }
        let average = cpus.iter().map(|cpu| cpu.cpu_usage()).sum::<f32>() / cpus.len() as f32;
        format!("{average:.0}%")
    }

    pub fn memory_label(&self) -> String {
        let total = self.system.total_memory();
        if total == 0 {
            return "N/A".into();
        }
        let used = self.system.used_memory();
        format!(
            "{:.1} / {:.1} GB",
            used as f64 / 1_073_741_824.0,
            total as f64 / 1_073_741_824.0
        )
    }

    pub fn cpu_fraction(&self) -> f32 {
        if !self.cpu_ready {
            return 0.0;
        }
        let cpus = self.system.cpus();
        if cpus.is_empty() {
            return 0.0;
        }
        (cpus.iter().map(|cpu| cpu.cpu_usage()).sum::<f32>() / cpus.len() as f32 / 100.0)
            .clamp(0.0, 1.0)
    }

    pub fn memory_fraction(&self) -> f32 {
        let total = self.system.total_memory();
        if total == 0 {
            return 0.0;
        }
        (self.system.used_memory() as f32 / total as f32).clamp(0.0, 1.0)
    }

    pub fn history(&self) -> Vec<(f32, f32)> {
        self.history.iter().copied().collect()
    }

    pub fn logical_cores(&self) -> usize {
        self.system.cpus().len()
    }

    pub fn os_label(&self) -> String {
        let name = System::name().unwrap_or_else(|| "Windows".into());
        let version = System::os_version().unwrap_or_else(|| "версия неизвестна".into());
        format!("Операционная система: {name} {version}")
    }
}

impl Default for SystemMonitor {
    fn default() -> Self {
        Self::new()
    }
}
