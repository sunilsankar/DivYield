use axum::extract::State;
use axum::Json;
use serde_json::{json, Value};

use crate::db::{is_sync_job_active, set_setting, setting, setting_opt};
use crate::error::ApiError;
use crate::routes::body::req_str;
use crate::AppState;

/// `GET /sync/status`
pub async fn status(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    let conn = state.db.get()?;
    let progress = state.sync_state.snapshot();
    let is_syncing = state.sync_state.is_running()
        || state.sync_state.lock.try_lock().is_err()
        || is_sync_job_active(&conn);

    let last_synced = setting_opt(&conn, "last_synced")
        .filter(|value| !value.is_empty())
        .or_else(|| setting_opt(&conn, "trading212_last_synced"));

    let step_msg = progress.step_message.clone().filter(|m| !m.is_empty());

    Ok(Json(json!({
        "is_syncing": is_syncing,
        "last_synced": last_synced,
        "trading212_status": setting(&conn, "trading212_sync_status", "disconnected"),
        "trading212_error": setting_opt(&conn, "trading212_sync_error"),
        "eodhd_status": Value::Null,
        "eodhd_last_enriched": Value::Null,
        "eodhd_error": Value::Null,
        "current_step": if is_syncing { progress.current_step } else { 0 },
        "total_steps": if is_syncing { progress.total_steps } else { 0 },
        "step_message": if is_syncing {
            json!(step_msg.unwrap_or_else(|| "Background sync in progress...".to_string()))
        } else {
            Value::Null
        },
        "last_result": state.sync_state.last_result(),
    })))
}

/// `POST /sync` - trigger one full read-only synchronization.
///
/// The pipeline runs in the background and the response returns immediately:
/// a dropped client connection can no longer kill a half-finished sync.
pub async fn run_sync(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    if state.sync_state.is_running() {
        return Ok(Json(json!({
            "success": false,
            "status": "already_running",
            "message": "A synchronization job is already actively running.",
            "holdings_count": 0,
            "orders_count": 0,
            "transactions_count": 0,
            "dividends_count": 0,
            "instruments_enriched": 0,
            "expected_dividends_added": 0,
            "account_currency": "EUR",
            "free_cash": 0.0,
            "total_cash": 0.0,
            "last_synced": Value::Null,
            "eodhd_status": Value::Null,
            "error": "concurrent_sync_blocked",
        })));
    }

    if !crate::services::combined_sync::spawn_sync(&state.db, &state.sync_state, "MANUAL") {
        return Ok(Json(json!({
            "success": false,
            "status": "already_running",
            "message": "A synchronization job is already actively running.",
            "error": "concurrent_sync_blocked",
        })));
    }

    Ok(Json(json!({
        "success": true,
        "status": "started",
        "message": "Synchronization started in the background.",
        "holdings_count": 0,
        "orders_count": 0,
        "transactions_count": 0,
        "dividends_count": 0,
        "instruments_enriched": 0,
        "expected_dividends_added": 0,
        "account_currency": "EUR",
        "free_cash": 0.0,
        "total_cash": 0.0,
        "last_synced": Value::Null,
        "eodhd_status": Value::Null,
        "error": Value::Null,
    })))
}

/// `GET /sync/settings`
pub async fn get_settings(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    let conn = state.db.get()?;
    Ok(Json(json!({ "sync_frequency": setting(&conn, "sync_frequency", "manual") })))
}

/// `POST /sync/settings`
pub async fn update_settings(
    State(state): State<AppState>,
    Json(payload): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    let frequency = req_str(&payload, "sync_frequency")?.trim().to_lowercase();
    if frequency != "manual" && frequency != "daily" {
        return Err(ApiError::http(
            400,
            "Sync frequency must be 'manual' or 'daily'",
        ));
    }

    let conn = state.db.get()?;
    set_setting(&conn, "sync_frequency", &frequency)?;
    crate::services::scheduler::sync_windows_task_scheduler(&frequency);

    Ok(Json(json!({ "success": true, "sync_frequency": frequency })))
}
