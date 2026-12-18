use axum::body::Bytes;
use axum::extract::State;
use axum::Json;
use serde_json::{json, Value};

use crate::error::ApiError;
use crate::routes::body;

pub async fn factory_reset(
    State(state): State<crate::AppState>,
    payload: Bytes,
) -> Result<Json<Value>, ApiError> {
    let payload: Value = if payload.is_empty() {
        json!({})
    } else {
        serde_json::from_slice(&payload).unwrap_or_else(|_| json!({}))
    };
    let clear_credentials = body::opt_bool(&payload, "clear_credentials", true);

    let conn = state.db.get()?;
    crate::db::reset_database(&conn)
        .map_err(|err| ApiError::http(500, format!("Failed to reset system: {err}")))?;

    if clear_credentials {
        crate::secrets::delete_trading212_credentials();
    }

    let message = if clear_credentials {
        "All database records and API credentials have been completely wiped."
    } else {
        "Database records have been completely wiped. API credentials were preserved."
    };

    Ok(Json(json!({
        "success": true,
        "message": message,
        "details": { "credentials_cleared": clear_credentials },
    })))
}
