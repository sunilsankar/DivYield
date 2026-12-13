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
    let is_syncing = is_sync_job_active(&conn);

    let last_synced = setting_opt(&conn, "last_synced")
        .filter(|value| !value.is_empty())
        .or_else(|| setting_opt(&conn, "trading212_last_synced"));

    Ok(Json(json!({
        "is_syncing": is_syncing,
        "last_synced": last_synced,
        "trading212_status": setting(&conn, "trading212_sync_status", "disconnected"),
        "trading212_error": setting_opt(&conn, "trading212_sync_error"),
        "eodhd_status": Value::Null,
        "eodhd_last_enriched": Value::Null,
        "eodhd_error": Value::Null,
        "current_step": if is_syncing { 1 } else { 0 },
        "total_steps": if is_syncing { 8 } else { 0 },
        "step_message": if is_syncing {
            json!("Background sync in progress...")
        } else {
            Value::Null
        },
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
    // shortcut: the Windows task scheduler hook is a no-op off Windows; add it with the packaging work.

    Ok(Json(json!({ "success": true, "sync_frequency": frequency })))
}
