//! Synchronization pipeline.
//!
//! Coordinates the Trading 212 read-only sync and the Yahoo Finance enrichment
//! into one idempotent run, guarded by an in-process lock and a SQLite lease.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use chrono::{SecondsFormat, Utc};
use serde_json::{json, Value};

use crate::db::{
    is_sync_job_active, release_sync_job, set_setting, try_acquire_sync_job, DbPool,
};
use crate::secrets::get_trading212_credentials;
use crate::services::t212_sync::sync_trading212;
use crate::services::yahoo_sync::enrich_portfolio;

#[derive(Clone, Default)]
pub struct SyncProgress {
    pub current_step: usize,
    pub total_steps: usize,
    pub step_message: Option<String>,
}

pub struct SyncState {
    pub progress: Mutex<SyncProgress>,
    pub lock: tokio::sync::Mutex<()>,
    running: AtomicBool,
    last_result: Mutex<Option<Value>>,
}

impl SyncState {
    pub fn new() -> Self {
        Self {
            progress: Mutex::new(SyncProgress {
                current_step: 0,
                total_steps: 8,
                step_message: None,
            }),
            lock: tokio::sync::Mutex::new(()),
            running: AtomicBool::new(false),
            last_result: Mutex::new(None),
        }
    }

    /// Claim the sync slot. False when a sync is already running.
    pub fn begin(&self) -> bool {
        !self.running.swap(true, Ordering::SeqCst)
    }

    /// True while a sync is in flight.
    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    /// Release the slot and remember the outcome for the UI.
    pub fn finish(&self, result: &Value) {
        if let Ok(mut last) = self.last_result.lock() {
            *last = Some(result.clone());
        }
        self.running.store(false, Ordering::SeqCst);
    }

    /// The result of the last finished sync, if any.
    pub fn last_result(&self) -> Option<Value> {
        self.last_result.lock().ok().and_then(|last| last.clone())
    }

    pub fn snapshot(&self) -> SyncProgress {
        self.progress.lock().map(|p| p.clone()).unwrap_or_default()
    }

    fn update(&self, step: usize, total: usize, message: &str) {
        if let Ok(mut p) = self.progress.lock() {
            p.current_step = step;
            p.total_steps = total;
            p.step_message = Some(message.to_string());
        }
    }

    fn clear(&self) {
        if let Ok(mut p) = self.progress.lock() {
            p.current_step = 0;
            p.total_steps = 8;
            p.step_message = None;
        }
    }
}

/// True when the last sync is missing or older than `max_age`.
///
/// Used by the Android launch sync: a fresh install has no `last_synced`.
pub fn sync_is_stale(last_synced: Option<&str>, max_age: chrono::Duration) -> bool {
    match last_synced.and_then(|value| chrono::DateTime::parse_from_rfc3339(value).ok()) {
        Some(time) => Utc::now().signed_duration_since(time) > max_age,
        None => true,
    }
}

/// Spawn the pipeline in the background. False when a sync is already running.
///
/// The running flag is claimed synchronously, so the caller can report
/// "started" without the risk of a status poll racing the worker.
pub fn spawn_sync(pool: &DbPool, state: &Arc<SyncState>, source: &'static str) -> bool {    if !state.begin() {
        return false;
    }
    let pool = pool.clone();
    let state = state.clone();
    tokio::spawn(async move {
        let result = run_pipeline(&pool, &state, source).await;
        state.finish(&result);
    });
    true
}

/// Execute the full synchronization pipeline.
///
/// The pipeline owns the "running" flag so a caller can await it without
/// holding an HTTP connection open for the whole run.
pub async fn run_combined_sync(pool: &DbPool, state: &Arc<SyncState>, source: &str) -> Value {
    if !state.begin() {
        return json!({
            "success": false,
            "status": "already_running",
            "message": "A synchronization job is already actively running.",
            "error": "concurrent_sync_blocked",
        });
    }
    let result = run_pipeline(pool, state, source).await;
    state.finish(&result);
    result
}

async fn run_pipeline(pool: &DbPool, state: &Arc<SyncState>, source: &str) -> Value {
    // Guard: in-process lock first, then the SQLite lease for other processes.
    let guard = match state.lock.try_lock() {
        Ok(g) => g,
        Err(_) => {
            return json!({
                "success": false,
                "status": "already_running",
                "message": "A synchronization job is already actively running.",
                "error": "concurrent_sync_blocked",
            });
        }
    };

    let job_id = {
        let conn = match pool.get() {
            Ok(c) => c,
            Err(e) => {
                return json!({
                    "success": false,
                    "status": "error",
                    "message": format!("Failed to open the database: {e}"),
                    "error": format!("Failed to open the database: {e}"),
                });
            }
        };
        if is_sync_job_active(&conn) {
            None
        } else {
            let mut conn = conn;
            try_acquire_sync_job(&mut conn, source, 600)
        }
    };
    let Some(job_id) = job_id else {
        return json!({
            "success": false,
            "status": "already_running",
            "message": "A synchronization job is already actively running.",
            "error": "concurrent_sync_blocked",
        });
    };

    state.update(1, 8, "Initializing synchronization...");
    let now_iso = Utc::now().to_rfc3339_opts(SecondsFormat::Micros, false);
    crate::log_info!("Sync started (source {source})");

    if get_trading212_credentials().is_none() {
        if let Ok(conn) = pool.get() {
            release_sync_job(&conn, job_id, "FAILED", Some("not_configured"));
        }
        drop(guard);
        state.clear();
        return json!({
            "success": false,
            "status": "not_configured",
            "message": "Trading 212 API credentials are not configured.",
            "holdings_count": 0,
            "orders_count": 0,
            "transactions_count": 0,
            "dividends_count": 0,
            "instruments_enriched": 0,
            "expected_dividends_added": 0,
            "last_synced": Value::Null,
        });
    }

    let mut progress = |step: usize, total: usize, message: &str| state.update(step, total, message);
    let t212_res = sync_trading212(pool, &mut progress).await;
    let overall_success = t212_res.success;

    let mut enriched_count = 0usize;
    let mut projected_count = 0usize;
    if overall_success && t212_res.holdings_count > 0 {
        state.update(
            8,
            8,
            "Enriching holdings & projecting upcoming dividends via Yahoo Finance...",
        );
        let mut progress = |_step: usize, _total: usize, message: &str| {
            // The enrichment is the last pipeline step: keep the step number.
            state.update(8, 8, message)
        };
        let res = enrich_portfolio(pool, &mut progress).await;
        enriched_count = res.enriched_count;
        projected_count = res.projected_events;
    } else if overall_success {
        // No holdings left: drop orphan forecast dividends.
        if let Ok(conn) = pool.get() {
            let _ = conn.execute(
                "DELETE FROM dividend_events WHERE status = 'EXPECTED' AND source = 'YFINANCE';",
                [],
            );
        }
    }

    let total_items = t212_res.holdings_count
        + t212_res.orders_count
        + t212_res.transactions_count
        + t212_res.dividends_count
        + projected_count;

    if let Ok(conn) = pool.get() {
        let _ = conn.execute(
            "INSERT INTO sync_log (provider, status, items_synced, error_message) VALUES ('COMBINED', ?, ?, ?);",
            rusqlite::params![
                if overall_success { "SUCCESS" } else { "FAILED" },
                total_items as i64,
                t212_res.error.clone().unwrap_or_default().chars().take(250).collect::<String>()
            ],
        );
        let _ = set_setting(&conn, "last_synced", &now_iso);
        release_sync_job(
            &conn,
            job_id,
            if overall_success { "COMPLETED" } else { "FAILED" },
            t212_res.error.as_deref(),
        );
        if overall_success {
            // shortcut: snapshots are only captured on syncs; holdings added via
            // data-tools get their first snapshot on the next sync. Upgrade: capture
            // in the manual-holding/manual-transaction handlers too.
            if let Err(err) = crate::services::reporting::capture_snapshot(&conn) {
                crate::log_error!("portfolio snapshot failed: {err}");
            }
        }
    }

    let summary_msg = format!(
        "Trading 212: {} holdings, {} received dividends. Yahoo Finance: {} upcoming dividends projected.",
        t212_res.holdings_count, t212_res.dividends_count, projected_count
    );

    if overall_success {
        crate::log_info!("Sync completed: {summary_msg}");
    } else {
        crate::log_error!(
            "Sync failed: {}",
            t212_res.error.as_deref().unwrap_or("unknown error")
        );
    }

    drop(guard);
    state.clear();

    json!({
        "success": overall_success,
        "status": if overall_success { "completed" } else { "error" },
        "message": summary_msg,
        "holdings_count": t212_res.holdings_count,
        "orders_count": t212_res.orders_count,
        "transactions_count": t212_res.transactions_count,
        "dividends_count": t212_res.dividends_count,
        "instruments_enriched": enriched_count,
        "expected_dividends_added": projected_count,
        "account_currency": t212_res.account_currency,
        "free_cash": t212_res.free_cash,
        "total_cash": t212_res.total_cash,
        "last_synced": now_iso,
        "error": t212_res.error,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_without_a_previous_sync() {
        assert!(sync_is_stale(None, chrono::Duration::hours(24)));
    }

    #[test]
    fn stale_after_the_max_age() {
        let old = (Utc::now() - chrono::Duration::hours(30)).to_rfc3339();
        assert!(sync_is_stale(Some(&old), chrono::Duration::hours(24)));
    }

    #[test]
    fn fresh_within_the_max_age() {
        let now = Utc::now().to_rfc3339();
        assert!(!sync_is_stale(Some(&now), chrono::Duration::hours(24)));
    }
}
