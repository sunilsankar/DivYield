//! Daily background synchronization scheduler.
//!
//! 1. In-process loop while DivYield is running.
//! 2. Windows Task Scheduler registration so the sync also runs when the app
//!    is closed (`divyield --worker-once`).

use chrono::{DateTime, Utc};

use crate::db::setting_opt;
use crate::services::combined_sync::run_combined_sync;
use crate::AppState;

const TASK_NAME: &str = "DivYieldDailySync";

/// Register or remove the Windows scheduled task. No-op on other platforms.
pub fn sync_windows_task_scheduler(freq: &str) -> bool {
    // ponytail: schtasks.exe native Windows CLI; upgrade to COM API (win32com) if elevation prompts occur
    if !cfg!(windows) {
        return false;
    }
    let exe = match std::env::current_exe() {
        Ok(path) => path,
        Err(_) => return false,
    };
    let command = format!("\"{}\" --worker-once", exe.display());
    let result = if freq == "daily" {
        std::process::Command::new("schtasks")
            .args([
                "/Create",
                "/TN",
                TASK_NAME,
                "/SC",
                "DAILY",
                "/ST",
                "03:00",
                "/TR",
                &command,
                "/F",
            ])
            .output()
    } else {
        std::process::Command::new("schtasks")
            .args(["/Delete", "/TN", TASK_NAME, "/F"])
            .output()
    };
    matches!(result, Ok(out) if out.status.success())
}

/// True when daily auto-sync is enabled and due (>24h since last_synced).
pub async fn check_and_run_auto_sync(state: &AppState) -> bool {
    let frequency = {
        let conn = match state.db.get() {
            Ok(conn) => conn,
            Err(_) => return false,
        };
        crate::db::setting(&conn, "sync_frequency", "manual")
    };
    if frequency != "daily" {
        return false;
    }

    let last_synced = {
        let conn = match state.db.get() {
            Ok(conn) => conn,
            Err(_) => return false,
        };
        setting_opt(&conn, "last_synced")
    };

    let mut is_due = true;
    if let Some(last_synced) = last_synced {
        if let Ok(last) = DateTime::parse_from_rfc3339(&last_synced.replace('Z', "+00:00")) {
            if (Utc::now() - last.with_timezone(&Utc)).num_seconds() < 24 * 3600 {
                is_due = false;
            }
        }
    }

    if is_due {
        run_combined_sync(&state.db, &state.sync_state, "AUTO").await;
        // The React Native app runs the dividend discovery as a second, separate
        // job after the data sync; the same happens here.
        crate::services::future_investments::spawn_discovery(state);
        return true;
    }
    false
}

/// Periodic loop running during app runtime to trigger auto-sync if due.
pub fn spawn_scheduler(state: AppState) {
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(1800)).await;
            let _ = check_and_run_auto_sync(&state).await;
        }
    });
}
