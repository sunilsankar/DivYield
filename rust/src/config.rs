use std::path::PathBuf;

pub const APP_NAME: &str = "DivYield";
pub const APP_VERSION: &str = "0.9.0-alpha2";
pub const API_V1_PREFIX: &str = "/api/v1";

/// Packaged builds store data in the OS app-data dir; dev builds use the repo's
/// ./data so the Python and Rust backends share one SQLite file during the migration.
pub fn data_dir() -> PathBuf {
    let dir = if let Some(dir) = std::env::var_os("DIVYIELD_DATA_DIR") {
        PathBuf::from(dir)
    } else {
        platform_dir()
    };
    std::fs::create_dir_all(&dir).ok();
    dir.canonicalize().unwrap_or(dir)
}

#[cfg(target_os = "android")]
fn platform_dir() -> PathBuf {
    // shortcut: ndk-context resolves the app-private files dir; upgrade to
    // Tauri's path resolver if scoped-storage paths are ever needed.
    ndk_context::android_context()
        .map(|ctx| ctx.files_dir().to_path_buf())
        .unwrap_or_else(|_| PathBuf::from("/data/data/com.divyield.app/files"))
}

#[cfg(not(target_os = "android"))]
fn platform_dir() -> PathBuf {
    if cfg!(debug_assertions) {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data")
    } else if cfg!(target_os = "windows") {
        PathBuf::from(std::env::var("APPDATA").unwrap_or_default()).join(APP_NAME)
    } else if cfg!(target_os = "macos") {
        home().join("Library/Application Support").join(APP_NAME)
    } else {
        home().join(".local/share").join(APP_NAME)
    }
}

pub fn db_path() -> PathBuf {
    data_dir().join("divyield.db")
}

pub fn log_path() -> PathBuf {
    data_dir().join("divyield.log")
}

fn home() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_default())
}
