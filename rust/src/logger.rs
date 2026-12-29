//! Minimal rotating file logger, mirroring the Python backend's log file
//! (`data/divyield.log`, 5 MB per file, 3 backups).

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use chrono::Local;

const MAX_BYTES: u64 = 5 * 1024 * 1024;
const BACKUPS: usize = 3;
static ENABLED: AtomicBool = AtomicBool::new(false);

fn handle() -> &'static Mutex<Option<std::fs::File>> {
    static HANDLE: OnceLock<Mutex<Option<std::fs::File>>> = OnceLock::new();
    HANDLE.get_or_init(|| Mutex::new(None))
}

/// Whether file-based application & network diagnostic logging is enabled.
pub fn is_enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// Ensure parent directories exist and create/open the log file at `path`.
fn create_log_file_at(path: &Path) -> std::io::Result<std::fs::File> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    OpenOptions::new().create(true).append(true).open(path)
}

/// Toggle diagnostic file logging and, when enabling, create the log path immediately.
pub fn set_enabled(enabled: bool) -> std::io::Result<PathBuf> {
    let path = crate::config::log_path();
    let mut guard = handle().lock().unwrap_or_else(|err| err.into_inner());
    ENABLED.store(enabled, Ordering::Relaxed);
    if enabled {
        let mut file = create_log_file_at(&path)?;
        let line = format!(
            "{} [INFO] divyield: Diagnostic logging enabled ({})\n",
            Local::now().format("%Y-%m-%d %H:%M:%S"),
            path.display()
        );
        let _ = file.write_all(line.as_bytes());
        *guard = Some(file);
    } else {
        *guard = None;
    }
    Ok(path)
}

/// Rotate the log file when it grows past the size limit. Returns true if rotated.
fn rotate(path: &Path) -> bool {
    let size = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    if size < MAX_BYTES {
        return false;
    }
    for index in (1..=BACKUPS).rev() {
        let from = path.with_extension(format!("log.{index}"));
        let to = path.with_extension(format!("log.{}", index + 1));
        if from.exists() {
            if index == BACKUPS {
                let _ = fs::remove_file(&from);
            } else {
                let _ = fs::rename(&from, &to);
            }
        }
    }
    let _ = fs::rename(path, path.with_extension("log.1"));
    true
}

/// Write one formatted line to stderr and, when enabled, to the rotating log file.
pub fn log(level: &str, message: &str) {
    let line = format!(
        "{} [{}] divyield: {}\n",
        Local::now().format("%Y-%m-%d %H:%M:%S"),
        level,
        message
    );
    eprint!("{line}");

    if !is_enabled() {
        return;
    }

    let path = crate::config::log_path();
    let mut guard = handle().lock().unwrap_or_else(|err| err.into_inner());
    if rotate(&path) {
        *guard = None;
    }
    if guard.is_none() {
        *guard = create_log_file_at(&path).ok();
    }
    if let Some(file) = guard.as_mut() {
        let _ = file.write_all(line.as_bytes());
    }
}

#[macro_export]
macro_rules! log_info {
    ($($arg:tt)*) => { $crate::logger::log("INFO", &format!($($arg)*)) };
}

#[macro_export]
macro_rules! log_error {
    ($($arg:tt)*) => { $crate::logger::log("ERROR", &format!($($arg)*)) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_log_file_creates_missing_parent_dirs_and_file() {
        let dir = tempfile::tempdir().unwrap();
        let nested = dir.path().join("logs").join("nested").join("divyield.log");
        assert!(!nested.exists());
        let mut file = create_log_file_at(&nested).unwrap();
        writeln!(file, "hello").unwrap();
        assert!(nested.is_file());
    }
}
