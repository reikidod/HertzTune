use crate::{
    memory::SharedSystem,
    persistence::RamConfig,
};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    rc::Rc,
    time::Instant,
};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};

#[derive(Debug, Clone)]
pub struct ProcessSnapshot {
    pub pid: u32,
    pub name: String,
    pub memory_mb: u64,
    pub cpu_usage: f32,
    pub idle_seconds: u64,
    pub close_requested: bool,
    pub is_foreground: bool,
    pub protected: bool,
}

pub struct RamManager {
    system: SharedSystem,
    config: RamConfig,
    // PID -> (process creation time, last time it was foreground).
    // The timer is updated for every live process, even while it has no visible window.
    last_foreground: HashMap<u32, (u64, Instant)>,
    close_requested: HashSet<u32>,
    processes: Vec<ProcessSnapshot>,
    last_action: String,
}

impl RamManager {
    #[allow(dead_code)] // Compatibility constructor; the app injects the shared System instance.
    pub fn new(config: RamConfig) -> Self {
        Self::with_shared_system(config, Rc::new(RefCell::new(System::new())))
    }

    pub fn with_shared_system(config: RamConfig, system: SharedSystem) -> Self {
        let mut manager = Self {
            system,
            config: RamConfig::default(),
            last_foreground: HashMap::new(),
            close_requested: HashSet::new(),
            processes: Vec::new(),
            last_action: "Автозакрытие выключено. Все приложения защищены по умолчанию.".into(),
        };
        manager.set_config(config);
        manager
    }

    pub fn refresh_now(&mut self) {
        let mut system = self.system.borrow_mut();
        system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing().with_memory().with_cpu(),
        );

        let visible_pids = platform::visible_window_pids();
        let fullscreen_pids = platform::fullscreen_window_pids();
        let foreground_pid = platform::foreground_pid();
        let now = Instant::now();
        let mut live_pids = HashSet::new();
        let mut snapshots = Vec::new();
        let total_memory = system.total_memory();
        let used_memory = system.used_memory();
        let memory_pressure = total_memory > 0
            && used_memory
                >= total_memory.saturating_mul(self.config.memory_pressure_percent as u64) / 100;
        let idle_limit = u64::from(self.config.idle_minutes) * 60;
        let memory_limit = u64::from(self.config.min_memory_mb) * 1_048_576;

        for (pid, process) in system.processes() {
            let process_id = pid.as_u32();
            if process_id == std::process::id() {
                continue;
            }
            live_pids.insert(process_id);

            let started_at = process.start_time();
            let idle_entry = self.last_foreground.entry(process_id).or_insert((started_at, now));
            if idle_entry.0 != started_at {
                // A PID was recycled; never inherit the old process' idle timer or close request.
                *idle_entry = (started_at, now);
                self.close_requested.remove(&process_id);
            }

            let is_foreground = foreground_pid == Some(process_id);
            if is_foreground {
                self.last_foreground.insert(process_id, (started_at, now));
            }
            let last_foreground = self
                .last_foreground
                .get(&process_id)
                .map(|(_, instant)| *instant)
                .unwrap_or(now);
            let idle_seconds = now.duration_since(last_foreground).as_secs();

            // Maintain idle timers for all live processes; only show and consider apps with windows.
            if !visible_pids.contains(&process_id) {
                continue;
            }
            let name = process.name().to_string_lossy().into_owned();
            if name.trim().is_empty() {
                continue;
            }

            let system_protected = is_protected_process(&name) || fullscreen_pids.contains(&process_id);
            let protected = system_protected || contains_name(&self.config.keep_processes, &name);
            let selected_for_close = !protected
                && contains_name(&self.config.auto_close_processes, &name);
            let already_requested = self.close_requested.contains(&process_id);

            if self.config.auto_close_enabled
                && selected_for_close
                && !is_foreground
                && memory_pressure
                && idle_seconds >= idle_limit
                && process.memory() >= memory_limit
                && !already_requested
            {
                match platform::request_close_windows(process_id) {
                    Ok(window_count) => {
                        self.close_requested.insert(process_id);
                        self.last_action = format!(
                            "{}: отправлен запрос WM_CLOSE (окон: {}). Принудительное завершение не выполнялось.",
                            name, window_count
                        );
                    }
                    Err(error) => {
                        self.last_action = format!("Не удалось закрыть {}: {}", name, error);
                    }
                }
            }

            snapshots.push(ProcessSnapshot {
                pid: process_id,
                name,
                memory_mb: process.memory() / 1_048_576,
                cpu_usage: process.cpu_usage(),
                idle_seconds,
                close_requested: self.close_requested.contains(&process_id),
                is_foreground,
                protected: system_protected,
            });
        }

        drop(system);
        self.last_foreground
            .retain(|process_id, _| live_pids.contains(process_id));
        self.close_requested
            .retain(|process_id| live_pids.contains(process_id));
        snapshots.sort_by_key(|snapshot| std::cmp::Reverse(snapshot.memory_mb));
        self.processes = snapshots;
    }

    pub fn config(&self) -> &RamConfig {
        &self.config
    }

    pub fn set_config(&mut self, mut config: RamConfig) {
        config.validate_and_normalize();
        let keep = config.keep_processes.iter().cloned().collect::<HashSet<_>>();
        config.auto_close_processes.retain(|name| {
            !keep.contains(name) && !is_protected_process(name)
        });
        self.config = config;
    }

    pub fn processes(&self) -> &[ProcessSnapshot] {
        &self.processes
    }

    pub fn used_memory_mb(&self) -> u64 {
        self.system.borrow().used_memory() / 1_048_576
    }

    pub fn total_memory_mb(&self) -> u64 {
        self.system.borrow().total_memory() / 1_048_576
    }

    pub fn available_memory_mb(&self) -> u64 {
        self.system.borrow().available_memory() / 1_048_576
    }

    pub fn memory_fraction(&self) -> f32 {
        let system = self.system.borrow();
        let total = system.total_memory();
        if total == 0 {
            return 0.0;
        }
        (system.used_memory() as f32 / total as f32).clamp(0.0, 1.0)
    }

    pub fn last_action(&self) -> &str {
        &self.last_action
    }

    pub fn is_protected(&self, name: &str) -> bool {
        is_protected_process(name)
    }

    pub fn is_kept(&self, name: &str) -> bool {
        self.is_protected(name)
            || contains_name(&self.config.keep_processes, name)
            || !contains_name(&self.config.auto_close_processes, name)
    }

    pub fn is_selected_for_close(&self, name: &str) -> bool {
        !self.is_kept(name) && contains_name(&self.config.auto_close_processes, name)
    }

    pub fn set_process_kept(&mut self, name: &str, keep: bool) {
        let normalized = name.trim().to_ascii_lowercase();
        if normalized.is_empty() || is_protected_process(&normalized) {
            return;
        }

        self.config
            .keep_processes
            .retain(|entry| !entry.eq_ignore_ascii_case(&normalized));
        self.config
            .auto_close_processes
            .retain(|entry| !entry.eq_ignore_ascii_case(&normalized));

        if keep {
            self.config.keep_processes.push(normalized);
        } else {
            self.config.auto_close_processes.push(normalized);
        }
    }

    pub fn terminate_now(&mut self, process_id: u32) -> Result<(), String> {
        if !self.config.force_terminate_enabled {
            return Err("Ручное принудительное завершение выключено в настройках помощника ОЗУ".into());
        }

        let process = self
            .processes
            .iter()
            .find(|process| process.pid == process_id)
            .ok_or_else(|| "Приложение уже завершилось. Обновите список процессов.".to_string())?;
        if process.protected {
            return Err("Этот системный процесс защищён от завершения".into());
        }
        if process.is_foreground || platform::foreground_pid() == Some(process_id) {
            return Err("Нельзя принудительно завершить приложение, которое сейчас находится в фокусе".into());
        }

        let process_name = process.name.clone();
        platform::terminate_process(process_id, &process_name)?;
        self.close_requested.remove(&process_id);
        self.last_action = format!(
            "{} (PID {}): пользователь подтвердил принудительное завершение.",
            process_name, process_id
        );
        Ok(())
    }

    pub fn request_close_now(&mut self, process_id: u32) -> Result<(), String> {
        let process = self
            .processes
            .iter()
            .find(|process| process.pid == process_id)
            .ok_or_else(|| "Приложение уже завершилось или больше не имеет видимого окна".to_string())?;
        if process.protected {
            return Err("Этот системный процесс защищён".into());
        }
        let process_name = process.name.clone();

        match platform::request_close_windows(process_id) {
            Ok(window_count) => {
                self.close_requested.insert(process_id);
                self.last_action = format!(
                    "{}: пользователем отправлен запрос WM_CLOSE (окон: {}).",
                    process_name, window_count
                );
                Ok(())
            }
            Err(error) => Err(error),
        }
    }
}

fn contains_name(names: &[String], name: &str) -> bool {
    names
        .iter()
        .any(|entry| entry.eq_ignore_ascii_case(name.trim()))
}

fn is_protected_process(name: &str) -> bool {
    // Conservative allow-list: these applications commonly own audio, voice,
    // streaming, browser or real-time network sessions and must not be auto-closed.
    matches!(
        name.trim().to_ascii_lowercase().as_str(),
        "system"
            | "registry"
            | "smss.exe"
            | "csrss.exe"
            | "wininit.exe"
            | "services.exe"
            | "lsass.exe"
            | "winlogon.exe"
            | "svchost.exe"
            | "dwm.exe"
            | "fontdrvhost.exe"
            | "explorer.exe"
            | "sihost.exe"
            | "taskhostw.exe"
            | "runtimebroker.exe"
            | "startmenuexperiencehost.exe"
            | "shellexperiencehost.exe"
            | "applicationframehost.exe"
            | "securityhealthservice.exe"
            | "msmpeng.exe"
            | "audiodg.exe"
            | "ctfmon.exe"
            | "conhost.exe"
            | "dllhost.exe"
            | "spoolsv.exe"
            | "searchhost.exe"
            | "textinputhost.exe"
            | "trustedinstaller.exe"
            | "searchindexer.exe"
            | "securityhealthhost.exe"
            | "mssense.exe"
            | "nissrv.exe"
            | "wudfhost.exe"
            | "avastsvc.exe"
            | "avastui.exe"
            | "avgsvc.exe"
            | "avgui.exe"
            | "bdagent.exe"
            | "bdservicehost.exe"
            | "ekrn.exe"
            | "egui.exe"
            | "sophoshealth.exe"
            | "sophosui.exe"
            | "chrome.exe"
            | "msedge.exe"
            | "firefox.exe"
            | "brave.exe"
            | "opera.exe"
            | "vivaldi.exe"
            | "discord.exe"
            | "teams.exe"
            | "ms-teams.exe"
            | "skype.exe"
            | "zoom.exe"
            | "slack.exe"
            | "telegram.exe"
            | "signal.exe"
            | "whatsapp.exe"
            | "steam.exe"
            | "steamwebhelper.exe"
            | "obs64.exe"
            | "obs32.exe"
            | "spotify.exe"
            | "vlc.exe"
            | "voicemeeter.exe"
            | "reaper.exe"
            | "audacity.exe"
            | "gamebarpresencewriter.exe"
    )
}

#[cfg(windows)]
mod platform {
    use std::{
        collections::HashSet,
        ffi::OsString,
        os::windows::ffi::OsStringExt,
        path::Path,
    };
    use windows_sys::Win32::{
        Foundation::{BOOL, HWND, LPARAM, RECT, CloseHandle},
        System::Threading::{OpenProcess, QueryFullProcessImageNameW, TerminateProcess},
        UI::WindowsAndMessaging::{
            EnumWindows, GetForegroundWindow, GetSystemMetrics, GetWindowRect,
            GetWindowThreadProcessId, IsWindowVisible, PostMessageW,
            SM_CXSCREEN, SM_CYSCREEN, WM_CLOSE,
        },
    };

    struct WindowPidList {
        pids: HashSet<u32>,
    }

    unsafe extern "system" fn collect_visible_window(hwnd: HWND, parameter: LPARAM) -> BOOL {
        // SAFETY: EnumWindows calls this callback synchronously with a pointer to WindowPidList.
        let state = unsafe { &mut *(parameter as *mut WindowPidList) };
        if unsafe { IsWindowVisible(hwnd) } != 0 {
            let mut process_id = 0;
            // SAFETY: hwnd is supplied by EnumWindows and process_id is a valid output pointer.
            unsafe { GetWindowThreadProcessId(hwnd, &mut process_id) };
            if process_id != 0 {
                state.pids.insert(process_id);
            }
        }
        1
    }

    struct CloseWindowList {
        process_id: u32,
        windows: Vec<HWND>,
    }

    unsafe extern "system" fn collect_process_window(
        hwnd: HWND,
        parameter: LPARAM,
    ) -> BOOL {
        // SAFETY: EnumWindows calls this callback synchronously with a pointer to CloseWindowList.
        let state = unsafe { &mut *(parameter as *mut CloseWindowList) };
        if unsafe { IsWindowVisible(hwnd) } != 0 {
            let mut process_id = 0;
            // SAFETY: hwnd is supplied by EnumWindows and process_id is a valid output pointer.
            unsafe { GetWindowThreadProcessId(hwnd, &mut process_id) };
            if process_id == state.process_id {
                state.windows.push(hwnd);
            }
        }
        1
    }

    pub fn visible_window_pids() -> HashSet<u32> {
        let mut state = WindowPidList {
            pids: HashSet::new(),
        };
        // SAFETY: The pointer remains valid until EnumWindows has completed its synchronous callback.
        let _ = unsafe {
            EnumWindows(
                Some(collect_visible_window),
                &mut state as *mut WindowPidList as LPARAM,
            )
        };
        state.pids
    }

    struct FullscreenPidList {
        pids: HashSet<u32>,
    }

    unsafe extern "system" fn collect_fullscreen_window(hwnd: HWND, parameter: LPARAM) -> BOOL {
        // SAFETY: EnumWindows calls this callback synchronously with a pointer to FullscreenPidList.
        let state = unsafe { &mut *(parameter as *mut FullscreenPidList) };
        if unsafe { IsWindowVisible(hwnd) } == 0 {
            return 1;
        }

        let mut process_id = 0;
        // SAFETY: hwnd is supplied by EnumWindows and process_id is a valid output pointer.
        unsafe { GetWindowThreadProcessId(hwnd, &mut process_id) };
        if process_id == 0 {
            return 1;
        }

        let mut rect: RECT = unsafe { std::mem::zeroed() };
        // SAFETY: rect is a valid output buffer and hwnd comes from EnumWindows.
        let has_rect = unsafe { GetWindowRect(hwnd, &mut rect) } != 0;
        let width = rect.right.saturating_sub(rect.left).unsigned_abs();
        let height = rect.bottom.saturating_sub(rect.top).unsigned_abs();
        let screen_width = unsafe { GetSystemMetrics(SM_CXSCREEN) }.max(0) as u32;
        let screen_height = unsafe { GetSystemMetrics(SM_CYSCREEN) }.max(0) as u32;

        if has_rect
            && screen_width > 0
            && screen_height > 0
            && width >= screen_width.saturating_sub(2)
            && height >= screen_height.saturating_sub(2)
        {
            state.pids.insert(process_id);
        }
        1
    }

    pub fn fullscreen_window_pids() -> HashSet<u32> {
        let mut state = FullscreenPidList {
            pids: HashSet::new(),
        };
        // SAFETY: state remains valid until EnumWindows completes its synchronous callbacks.
        let _ = unsafe {
            EnumWindows(
                Some(collect_fullscreen_window),
                &mut state as *mut FullscreenPidList as LPARAM,
            )
        };
        state.pids
    }

    pub fn foreground_pid() -> Option<u32> {
        // SAFETY: GetForegroundWindow has no preconditions.
        let window = unsafe { GetForegroundWindow() };
        if window.is_null() {
            return None;
        }

        let mut process_id = 0;
        // SAFETY: window is the current foreground HWND and process_id is a valid output pointer.
        unsafe { GetWindowThreadProcessId(window, &mut process_id) };
        (process_id != 0).then_some(process_id)
    }

    pub fn terminate_process(process_id: u32, expected_name: &str) -> Result<(), String> {
        if foreground_pid() == Some(process_id) {
            return Err("Приложение стало активным — завершение отменено".into());
        }

        // PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION.
        let handle = unsafe { OpenProcess(0x0001 | 0x1000, 0, process_id) };
        if handle.is_null() {
            return Err("Windows отказала в доступе к процессу. Проверьте права администратора и повторите сканирование.".into());
        }

        let result = (|| {
            let mut image_path = [0_u16; 32_768];
            let mut length = image_path.len() as u32;
            // SAFETY: handle is an open process handle; the buffer and length pointer are valid.
            if unsafe { QueryFullProcessImageNameW(handle, 0, image_path.as_mut_ptr(), &mut length) } == 0 {
                return Err("Не удалось подтвердить исполняемый файл процесса".into());
            }
            let image_path = OsString::from_wide(&image_path[..length as usize]);
            let actual_name = Path::new(&image_path)
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or_default();
            if !actual_name.eq_ignore_ascii_case(expected_name) {
                return Err("PID уже принадлежит другому приложению. Обновите список процессов.".into());
            }
            if super::is_protected_process(actual_name) {
                return Err("Windows защищает этот системный процесс".into());
            }

            if foreground_pid() == Some(process_id) {
                return Err("Приложение стало активным — завершение отменено".into());
            }

            // SAFETY: handle was opened with PROCESS_TERMINATE after verifying its image name.
            if unsafe { TerminateProcess(handle, 1) } == 0 {
                return Err("Windows не разрешила завершить процесс".into());
            }
            Ok(())
        })();

        // SAFETY: handle was returned by OpenProcess and is closed exactly once.
        unsafe { CloseHandle(handle) };
        result
    }

    pub fn request_close_windows(process_id: u32) -> Result<usize, String> {
        let mut state = CloseWindowList {
            process_id,
            windows: Vec::new(),
        };
        // SAFETY: The pointer remains valid until EnumWindows has completed its synchronous callback.
        let _ = unsafe {
            EnumWindows(
                Some(collect_process_window),
                &mut state as *mut CloseWindowList as LPARAM,
            )
        };

        let mut sent = 0;
        for window in state.windows {
            // SAFETY: WM_CLOSE is posted to a window handle returned by EnumWindows.
            if unsafe { PostMessageW(window, WM_CLOSE, 0, 0) } != 0 {
                sent += 1;
            }
        }

        if sent == 0 {
            Err("Не удалось найти доступное окно приложения для мягкого закрытия".into())
        } else {
            Ok(sent)
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use std::collections::HashSet;

    pub fn visible_window_pids() -> HashSet<u32> {
        HashSet::new()
    }

    pub fn foreground_pid() -> Option<u32> {
        None
    }

    pub fn fullscreen_window_pids() -> HashSet<u32> {
        HashSet::new()
    }

    pub fn request_close_windows(_: u32) -> Result<usize, String> {
        Err("Помощник ОЗУ доступен только в Windows".into())
    }

    pub fn terminate_process(_: u32, _: &str) -> Result<(), String> {
        Err("Принудительное завершение доступно только в Windows".into())
    }
}

#[cfg(test)]
mod tests {
    use super::is_protected_process;

    #[test]
    fn core_windows_processes_are_protected() {
        assert!(is_protected_process("csrss.exe"));
        assert!(is_protected_process("SVCHOST.EXE"));
        assert!(!is_protected_process("notepad.exe"));
    }

}
