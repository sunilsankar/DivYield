//! Minimal rotating file logger, mirroring the Python backend's log file
//! (`data/divyield.log`, 5 MB per file, 3 backups).

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::sync::{Mutex, OnceLock};

use chrono::Local;

const MAX_BYTES: u64 = 5 * 1024 * 1024;
const BACKUPS: usize = 3;

fn handle() -> &'static Mutex<Option<std::fs::File>> {
    static HANDLE: OnceLock<Mutex<Option<std::fs::File>>> = OnceLock::new();
    HANDLE.get_or_init(|| Mutex::new(None))
}

/// Rotate the log file when it grows past the size limit.
fn rotate(path: &std::path::Path) {
    let size = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    if size < MAX_BYTES {
        return;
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
}

/// Write one line to the console and to the log file.
pub fn log(level: &str, message: &str) {
    let line = format!(
        "{} [{}] divyield: {}\n",
        Local::now().format("%Y-%m-%d %H:%M:%S"),
        level,
        message
    );
    eprint!("{line}");

    let path = crate::config::log_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    rotate(&path);
    let mut guard = handle().lock().unwrap_or_else(|err| err.into_inner());
    if guard.is_none() {
        *guard = OpenOptions::new().create(true).append(true).open(&path).ok();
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
