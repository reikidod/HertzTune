use crate::memory::{self, SharedSystem, SystemSnapshot};
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};
use sysinfo::System;

/// One refresh clock and cached telemetry snapshot shared with RAM Assistant.
pub struct SystemMonitor {
    system: SharedSystem,
    last_refresh: Instant,
    refresh_interval: Duration,
    cpu_ready: bool,
    snapshot: SystemSnapshot,
    history: VecDeque<(f32, f32)>,
}

impl SystemMonitor {
    pub fn new() -> Self {
        let system = memory::new_shared_system();
        {
            let mut shared = system.borrow_mut();
            shared.refresh_memory();
            shared.refresh_cpu_usage();
        }
        let snapshot = SystemSnapshot::from_system(&system.borrow(), false);
        Self {
            system,
            last_refresh: Instant::now(),
            refresh_interval: Duration::from_secs(1),
            cpu_ready: false,
            snapshot,
            history: VecDeque::with_capacity(60),
        }
    }

    pub fn shared_system(&self) -> SharedSystem {
        self.system.clone()
    }

    /// Configure the telemetry sampling interval.
    pub fn set_refresh_interval(&mut self, seconds: u64) {
        self.refresh_interval = Duration::from_secs(seconds.clamp(1, 5));
    }

    /// Returns true only when the configured telemetry snapshot was refreshed.
    pub fn refresh_if_due(&mut self) -> bool {
        if self.last_refresh.elapsed() < self.refresh_interval {
            return false;
        }
        self.refresh_now();
        true
    }

    pub fn refresh_now(&mut self) {
        {
            let mut system = self.system.borrow_mut();
            system.refresh_cpu_usage();
            system.refresh_memory();
        }
        self.cpu_ready = true;
        self.snapshot = SystemSnapshot::from_system(&self.system.borrow(), self.cpu_ready);

        if self.history.len() == 60 {
            self.history.pop_front();
        }
        self.history.push_back((
            self.snapshot.cpu_fraction,
            self.snapshot.memory_fraction,
        ));
        self.last_refresh = Instant::now();
    }

    pub fn snapshot(&self) -> SystemSnapshot {
        self.snapshot
    }

    pub fn cpu_label(&self) -> String {
        if !self.cpu_ready {
            return "—".into();
        }
        format!("{:.0}%", self.snapshot.cpu_fraction * 100.0)
    }

    pub fn memory_label(&self) -> String {
        if self.snapshot.total_memory_bytes == 0 {
            return "N/A".into();
        }
        format!(
            "{:.1} / {:.1} GB",
            self.snapshot.used_memory_bytes as f64 / 1_073_741_824.0,
            self.snapshot.total_memory_bytes as f64 / 1_073_741_824.0
        )
    }

    pub fn cpu_fraction(&self) -> f32 {
        self.snapshot().cpu_fraction
    }

    pub fn memory_fraction(&self) -> f32 {
        self.snapshot().memory_fraction
    }

    pub fn history(&self) -> Vec<(f32, f32)> {
        self.history.iter().copied().collect()
    }

    pub fn logical_cores(&self) -> usize {
        self.snapshot.logical_cores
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

#[cfg(test)]
mod tests {
    use super::{Duration, SystemMonitor};

    #[test]
    fn refresh_interval_is_clamped_to_supported_range() {
        let mut monitor = SystemMonitor::new();

        monitor.set_refresh_interval(0);
        assert_eq!(monitor.refresh_interval, Duration::from_secs(1));

        monitor.set_refresh_interval(99);
        assert_eq!(monitor.refresh_interval, Duration::from_secs(5));
    }
}
