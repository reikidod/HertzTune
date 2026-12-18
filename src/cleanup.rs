use std::{
    fs,
    io,
    path::{Component, Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, TryRecvError},
        Arc, Mutex,
    },
    thread,
    time::{Duration, SystemTime},
};
use thiserror::Error;

const MINIMUM_FILE_AGE: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CleanupReport {
    /// Eligible files in a scan; successfully deleted files in a clean operation.
    pub files: usize,
    /// Total skipped entries, retained for the existing UI contract.
    pub skipped: usize,
    /// Candidate bytes in a scan; bytes successfully deleted in a clean operation.
    pub bytes: u64,
    pub scanned: usize,
    pub skipped_busy: usize,
    pub skipped_recent: usize,
    pub skipped_reparse: usize,
    pub errors: usize,
    pub cancelled: bool,
}

impl CleanupReport {
    pub fn size_label(self) -> String {
        format_bytes(self.bytes)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CleanupProgress {
    pub scanned: usize,
    pub deleted: usize,
    pub skipped: usize,
    pub cancelled: bool,
}

#[derive(Debug, Error)]
pub enum CleanupError {
    #[error("Не удалось создать рабочую задачу очистки: {0}")]
    Worker(String),
}

#[derive(Clone)]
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
            min_age: MINIMUM_FILE_AGE,
        }
    }

    #[cfg(test)]
    pub fn with_roots(roots: Vec<PathBuf>, min_age: Duration) -> Self {
        Self { roots, min_age }
    }

    #[cfg(test)]
    pub fn scan(&self) -> CleanupReport {
        self.run(false, None, None).unwrap_or_else(|error| {
            tracing::error!(error = %error, "temporary file scan failed");
            CleanupReport {
                errors: 1,
                skipped: 1,
                ..CleanupReport::default()
            }
        })
    }

    #[cfg(test)]
    pub fn clean(&self) -> CleanupReport {
        self.run(true, None, None).unwrap_or_else(|error| {
            tracing::error!(error = %error, "temporary file cleanup failed");
            CleanupReport {
                errors: 1,
                skipped: 1,
                ..CleanupReport::default()
            }
        })
    }

    pub fn spawn_scan(&self) -> CleanupTask {
        self.spawn(false)
    }

    pub fn spawn_clean(&self) -> CleanupTask {
        self.spawn(true)
    }

    fn spawn(&self, delete: bool) -> CleanupTask {
        let cleaner = self.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let progress = Arc::new(Mutex::new(CleanupProgress::default()));
        let worker_cancel = Arc::clone(&cancel);
        let worker_progress = Arc::clone(&progress);
        let (sender, receiver) = mpsc::channel();

        let failure_sender = sender.clone();
        let spawn_result = thread::Builder::new()
            .name(if delete {
                "hertztune-temp-clean".into()
            } else {
                "hertztune-temp-scan".into()
            })
            .spawn(move || {
                let result = cleaner.run(
                    delete,
                    Some(worker_cancel.as_ref()),
                    Some(worker_progress.as_ref()),
                );
                if let Err(error) = &result {
                    tracing::error!(error = %error, "background Temp operation failed");
                }
                let _ = sender.send(result);
            });
        if let Err(error) = spawn_result {
            let _ = failure_sender.send(Err(CleanupError::Worker(error.to_string())));
        }

        CleanupTask {
            cancel,
            progress,
            receiver,
        }
    }

    fn run(
        &self,
        delete: bool,
        cancel: Option<&AtomicBool>,
        progress: Option<&Mutex<CleanupProgress>>,
    ) -> Result<CleanupReport, CleanupError> {
        let cutoff = SystemTime::now()
            .checked_sub(self.min_age)
            .unwrap_or(SystemTime::UNIX_EPOCH);
        let mut report = CleanupReport::default();

        for root in &self.roots {
            if is_cancelled(cancel) {
                report.cancelled = true;
                break;
            }
            if root.components().any(|component| matches!(component, Component::ParentDir))
                || root.parent().is_none()
            {
                report.skipped += 1;
                report.skipped_reparse += 1;
                continue;
            }

            let root_metadata = match fs::symlink_metadata(root) {
                Ok(metadata) => metadata,
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    report.skipped += 1;
                    continue;
                }
                Err(error) => {
                    report.errors += 1;
                    report.skipped += 1;
                    tracing::warn!(path = %root.display(), error = %error, "cannot inspect Temp root");
                    continue;
                }
            };
            if root_metadata.file_type().is_symlink() || is_reparse_point(root).unwrap_or(true) {
                report.skipped += 1;
                report.skipped_reparse += 1;
                continue;
            }
            if !root_metadata.is_dir() {
                report.skipped += 1;
                report.errors += 1;
                continue;
            }

            let canonical_root = match fs::canonicalize(root) {
                Ok(path) => path,
                Err(error) => {
                    report.skipped += 1;
                    report.errors += 1;
                    tracing::warn!(path = %root.display(), error = %error, "cannot canonicalize Temp root");
                    continue;
                }
            };

            WalkContext {
                canonical_root: &canonical_root,
                cutoff,
                delete,
                cancel,
                progress,
            }
            .walk(&canonical_root, 0, &mut report);
        }

        if is_cancelled(cancel) {
            report.cancelled = true;
        }
        publish_progress(progress, &report);
        Ok(report)
    }
}

pub struct CleanupTask {
    cancel: Arc<AtomicBool>,
    progress: Arc<Mutex<CleanupProgress>>,
    receiver: Receiver<Result<CleanupReport, CleanupError>>,
}

impl CleanupTask {
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    pub fn progress(&self) -> CleanupProgress {
        self.progress
            .lock()
            .map(|progress| *progress)
            .unwrap_or_default()
    }

    pub fn try_result(&self) -> Option<Result<CleanupReport, CleanupError>> {
        match self.receiver.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(CleanupError::Worker(
                "рабочий поток завершился без результата".into(),
            ))),
        }
    }
}

fn is_cancelled(cancel: Option<&AtomicBool>) -> bool {
    cancel.is_some_and(|flag| flag.load(Ordering::Relaxed))
}

fn publish_progress(progress: Option<&Mutex<CleanupProgress>>, report: &CleanupReport) {
    if let Some(progress) = progress {
        if let Ok(mut state) = progress.lock() {
            state.scanned = report.scanned;
            state.deleted = report.files;
            state.skipped = report.skipped;
            state.cancelled = report.cancelled;
        }
    }
}

struct WalkContext<'a> {
    canonical_root: &'a Path,
    cutoff: SystemTime,
    delete: bool,
    cancel: Option<&'a AtomicBool>,
    progress: Option<&'a Mutex<CleanupProgress>>,
}

impl WalkContext<'_> {
    fn walk(&self, directory: &Path, depth: usize, report: &mut CleanupReport) {
        let canonical_root = self.canonical_root;
        let cutoff = self.cutoff;
        let delete = self.delete;
        let cancel = self.cancel;
        let progress = self.progress;

    if is_cancelled(cancel) {
        report.cancelled = true;
        publish_progress(progress, report);
        return;
    }
    if depth > 48 || !directory.starts_with(canonical_root) {
        report.skipped += 1;
        report.skipped_reparse += 1;
        publish_progress(progress, report);
        return;
    }

    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) => {
            report.errors += 1;
            report.skipped += 1;
            tracing::warn!(path = %directory.display(), error = %error, "cannot enumerate Temp directory");
            publish_progress(progress, report);
            return;
        }
    };

    for entry in entries {
        if is_cancelled(cancel) {
            report.cancelled = true;
            break;
        }

        let entry = match entry {
            Ok(entry) => entry,
            Err(_) => {
                report.errors += 1;
                report.skipped += 1;
                continue;
            }
        };
        let path = entry.path();
        report.scanned = report.scanned.saturating_add(1);

        if path.components().any(|component| matches!(component, Component::ParentDir)) {
            report.skipped += 1;
            report.skipped_reparse += 1;
            publish_progress(progress, report);
            continue;
        }

        let file_type = match entry.file_type() {
            Ok(file_type) => file_type,
            Err(error) => {
                report.errors += 1;
                report.skipped += 1;
                tracing::debug!(path = %path.display(), error = %error, "cannot read Temp entry type");
                continue;
            }
        };

        if file_type.is_symlink() || is_reparse_point(&path).unwrap_or(true) {
            report.skipped += 1;
            report.skipped_reparse += 1;
            publish_progress(progress, report);
            continue;
        }

        let canonical_path = match fs::canonicalize(&path) {
            Ok(path) if path.starts_with(canonical_root) => path,
            Ok(_) => {
                report.skipped += 1;
                report.skipped_reparse += 1;
                publish_progress(progress, report);
                continue;
            }
            Err(error) => {
                report.errors += 1;
                report.skipped += 1;
                tracing::debug!(path = %path.display(), error = %error, "cannot canonicalize Temp entry");
                continue;
            }
        };

        if file_type.is_dir() {
            self.walk(&canonical_path, depth + 1, report);
            // Directories are intentionally retained: the cleaner only removes files.
            continue;
        }

        if !file_type.is_file() {
            continue;
        }

        let metadata = match fs::metadata(&canonical_path) {
            Ok(metadata) => metadata,
            Err(_) => {
                report.errors += 1;
                report.skipped += 1;
                continue;
            }
        };
        let modified = match metadata.modified() {
            Ok(modified) => modified,
            Err(_) => {
                report.errors += 1;
                report.skipped += 1;
                continue;
            }
        };
        if modified > cutoff {
            report.skipped += 1;
            report.skipped_recent += 1;
            publish_progress(progress, report);
            continue;
        }

        let bytes = metadata.len();
        if delete {
            match fs::remove_file(&canonical_path) {
                Ok(()) => {
                    report.files = report.files.saturating_add(1);
                    report.bytes = report.bytes.saturating_add(bytes);
                }
                Err(error) if is_sharing_violation(&error) => {
                    report.skipped += 1;
                    report.skipped_busy += 1;
                }
                Err(error) => {
                    report.errors += 1;
                    report.skipped += 1;
                    tracing::debug!(path = %canonical_path.display(), error = %error, "cannot delete Temp file");
                }
            }
        } else {
            report.files = report.files.saturating_add(1);
            report.bytes = report.bytes.saturating_add(bytes);
        }
        publish_progress(progress, report);
    }
    }
}

fn is_sharing_violation(error: &io::Error) -> bool {
    matches!(error.raw_os_error(), Some(32 | 33))
}

#[cfg(windows)]
fn is_reparse_point(path: &Path) -> io::Result<bool> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileAttributesW, FILE_ATTRIBUTE_REPARSE_POINT, INVALID_FILE_ATTRIBUTES,
    };
    let wide = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect::<Vec<_>>();
    // SAFETY: wide is a NUL-terminated UTF-16 path buffer valid for the duration of the call.
    let attributes = unsafe { GetFileAttributesW(wide.as_ptr()) };
    if attributes == INVALID_FILE_ATTRIBUTES {
        return Err(io::Error::last_os_error());
    }
    Ok(attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0)
}

#[cfg(not(windows))]
fn is_reparse_point(path: &Path) -> io::Result<bool> {
    Ok(fs::symlink_metadata(path)?.file_type().is_symlink())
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

#[cfg(test)]
mod tests {
    use super::{CleanupReport, TempCleaner};
    use std::{
        fs::{self, File, FileTimes},
        io::Write,
        sync::atomic::{AtomicU64, Ordering},
        time::{Duration, SystemTime},
    };

    static NEXT_TEST_ROOT_ID: AtomicU64 = AtomicU64::new(1);

    fn test_root() -> std::path::PathBuf {
        let test_id = NEXT_TEST_ROOT_ID.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "hertztune-cleanup-test-{}-{test_id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("test Temp directory should be created");
        root
    }

    #[test]
    fn scan_only_selects_files_older_than_twenty_four_hours() {
        let root = test_root();
        let old_path = root.join("old.tmp");
        let new_path = root.join("new.tmp");
        File::create(&old_path).unwrap().write_all(b"old").unwrap();
        File::create(&new_path).unwrap().write_all(b"new").unwrap();

        let old = File::options().write(true).open(&old_path).unwrap();
        old.set_times(FileTimes::new().set_modified(SystemTime::now() - Duration::from_secs(25 * 60 * 60)))
            .unwrap();

        let cleaner = TempCleaner::with_roots(vec![root.clone()], Duration::from_secs(24 * 60 * 60));
        let report = cleaner.scan();
        assert_eq!(report.files, 1);
        assert_eq!(report.skipped_recent, 1);
        assert_eq!(report.bytes, 3);

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn clean_removes_only_eligible_files_and_reports_skips() {
        let root = test_root();
        let old_path = root.join("old.tmp");
        let recent_path = root.join("recent.tmp");
        File::create(&old_path).unwrap().write_all(b"12345").unwrap();
        File::create(&recent_path).unwrap().write_all(b"new").unwrap();
        File::options().write(true).open(&old_path).unwrap()
            .set_times(FileTimes::new().set_modified(SystemTime::now() - Duration::from_secs(25 * 60 * 60)))
            .unwrap();

        let report = TempCleaner::with_roots(vec![root.clone()], Duration::from_secs(24 * 60 * 60)).clean();
        assert_eq!(report.files, 1);
        assert_eq!(report.bytes, 5);
        assert_eq!(report.skipped_recent, 1);
        assert!(!old_path.exists());
        assert!(recent_path.exists());

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn default_report_starts_empty() {
        assert_eq!(CleanupReport::default().files, 0);
        assert_eq!(CleanupReport::default().skipped_busy, 0);
        assert_eq!(CleanupReport::default().skipped_recent, 0);
        assert_eq!(CleanupReport::default().errors, 0);
    }

    #[test]
    fn path_with_parent_component_is_rejected_before_scan() {
        let path = std::env::temp_dir().join("..").join("outside-temp");
        let report = TempCleaner::with_roots(
            vec![path],
            Duration::from_secs(24 * 60 * 60),
        )
        .scan();
        assert_eq!(report.files, 0);
        assert_eq!(report.skipped_reparse, 1);
    }
}
