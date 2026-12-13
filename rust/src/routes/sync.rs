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
    let is_syncing = state.sync_state.lock.try_lock().is_err() || is_sync_job_active(&conn);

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
    })))
}

/// `POST /sync` - trigger one full read-only synchronization.
pub async fn run_sync(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    let result = crate::services::combined_sync::run_combined_sync(
        &state.db,
        &state.sync_state,
        "MANUAL",
    )
    .await;

    let get = |key: &str| result.get(key).cloned().unwrap_or(Value::Null);
    let num = |key: &str| result.get(key).and_then(|v| v.as_f64()).unwrap_or(0.0);
    let count = |key: &str| result.get(key).and_then(|v| v.as_i64()).unwrap_or(0);
    let text = |key: &str| result.get(key).and_then(|v| v.as_str()).unwrap_or("").to_string();

    // Python: result.get("message") or result.get("error", "Sync finished")
    let message = match (text("message"), text("error")) {
        (message, _) if !message.is_empty() => message,
        (_, error) if !error.is_empty() => error,
        _ => "Sync finished".to_string(),
    };

    Ok(Json(json!({
        "success": get("success").as_bool().unwrap_or(false),
        "status": match result.get("status").and_then(|v| v.as_str()) {
            Some(status) => status.to_string(),
            None => "unknown".to_string(),
        },
        "message": message,
        "holdings_count": count("holdings_count"),
        "orders_count": count("orders_count"),
        "transactions_count": count("transactions_count"),
        "dividends_count": count("dividends_count"),
        "instruments_enriched": 0,
        "expected_dividends_added": 0,
        "account_currency": result
            .get("account_currency")
            .cloned()
            .unwrap_or_else(|| json!("EUR")),
        "free_cash": num("free_cash"),
        "total_cash": num("total_cash"),
        "last_synced": get("last_synced"),
        "eodhd_status": Value::Null,
        "error": get("error"),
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
