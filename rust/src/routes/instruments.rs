use axum::extract::State;
use axum::Json;
use serde_json::{json, Value};

use crate::db::setting_opt;
use crate::error::ApiError;
use crate::secrets::get_trading212_credentials;
use crate::services::future_investments::{load_candidates, spawn_discovery};
use crate::AppState;

/// `POST /instruments/discover` - start the future investment discovery sync.
///
/// The job runs in the background; poll `GET /instruments/discover/status`
/// for its progress.
pub async fn discover(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    if get_trading212_credentials().is_none() {
        return Err(ApiError::http(
            400,
            "Trading 212 API credentials are not configured.",
        ));
    }
    let started = spawn_discovery(&state);
    Ok(Json(json!({ "started": started })))
}

/// `GET /instruments/discover/status` - progress of the discovery sync.
pub async fn discover_status(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    let conn = state.db.get()?;
    let progress = state.discovery_state.snapshot();
    let candidates = load_candidates(&state);
    Ok(Json(json!({
        "is_syncing": state.discovery_state.is_running(),
        "processed": progress.processed,
        "total": progress.total,
        "step_message": progress.step_message,
        "last_result": state.discovery_state.last_result(),
        "last_synced": setting_opt(&conn, "future_investment_last_synced"),
        "count": candidates.len(),
    })))
}

/// `GET /instruments/candidates` - the validated dividend candidates.
pub async fn candidates(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    let conn = state.db.get()?;
    let candidates = load_candidates(&state);
    Ok(Json(json!({
        "candidates": candidates,
        "count": candidates.len(),
        "last_synced": setting_opt(&conn, "future_investment_last_synced"),
        "is_syncing": state.discovery_state.is_running(),
    })))
}
