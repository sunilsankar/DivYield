use axum::extract::State;
use axum::Json;
use chrono::{SecondsFormat, Utc};
use serde::Serialize;

use crate::{config, AppState};

#[derive(Serialize)]
pub struct HealthResponse {
    pub status: String,
    pub app: String,
    pub version: String,
    pub database: String,
    pub timestamp: String,
    pub log_path: String,
}

pub async fn health(State(state): State<AppState>) -> Json<HealthResponse> {
    let database = match state.db.get() {
        Ok(conn) => match conn.query_row("SELECT 1", [], |_| Ok(())) {
            Ok(_) => "ok".to_string(),
            Err(err) => format!("error: {err}"),
        },
        Err(err) => format!("error: {err}"),
    };

    Json(HealthResponse {
        status: if database == "ok" { "ok" } else { "degraded" }.to_string(),
        app: config::APP_NAME.to_string(),
        version: config::APP_VERSION.to_string(),
        database,
        // "+00:00" offset (not "Z") to match the Python backend's isoformat output.
        timestamp: Utc::now().to_rfc3339_opts(SecondsFormat::Micros, false),
        log_path: config::log_path().to_string_lossy().to_string(),
    })
}
