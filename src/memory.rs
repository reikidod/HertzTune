use std::{cell::RefCell, rc::Rc};
use sysinfo::System;

/// One shared sysinfo instance for the application's metrics and process inventory.
pub type SharedSystem = Rc<RefCell<System>>;

pub fn new_shared_system() -> SharedSystem {
    Rc::new(RefCell::new(System::new()))
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SystemSnapshot {
    pub cpu_fraction: f32,
    pub memory_fraction: f32,
    pub used_memory_bytes: u64,
    pub total_memory_bytes: u64,
    pub available_memory_bytes: u64,
    pub logical_cores: usize,
}

impl SystemSnapshot {
    pub fn from_system(system: &System, cpu_ready: bool) -> Self {
        let cpus = system.cpus();
        let cpu_fraction = if !cpu_ready || cpus.is_empty() {
            0.0
        } else {
            cpus.iter().map(|cpu| cpu.cpu_usage()).sum::<f32>() / cpus.len() as f32 / 100.0
        };
        let total_memory_bytes = system.total_memory();
        let used_memory_bytes = system.used_memory();
        let memory_fraction = if total_memory_bytes == 0 {
            0.0
        } else {
            used_memory_bytes as f32 / total_memory_bytes as f32
        };

        Self {
            cpu_fraction: cpu_fraction.clamp(0.0, 1.0),
            memory_fraction: memory_fraction.clamp(0.0, 1.0),
            used_memory_bytes,
            total_memory_bytes,
            available_memory_bytes: system.available_memory(),
            logical_cores: cpus.len(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{new_shared_system, SystemSnapshot};

    #[test]
    fn memory_snapshot_uses_the_shared_system_instance() {
        let shared = new_shared_system();
        shared.borrow_mut().refresh_memory();
        let snapshot = SystemSnapshot::from_system(&shared.borrow(), false);
        assert!(snapshot.memory_fraction.is_finite());
        assert!(snapshot.memory_fraction >= 0.0);
        assert!(snapshot.memory_fraction <= 1.0);
    }
}
