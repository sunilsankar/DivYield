use axum::extract::State;
use axum::Json;
use serde_json::{json, Value};

use crate::db::{delete_setting, setting, setting_opt};
use crate::error::ApiError;
use crate::routes::body::{opt_pattern, opt_str, req_str_min};
use crate::secrets;
use crate::AppState;

const ENVIRONMENT_PATTERN: &str = "^(live|demo)$";

/// `GET /connections`
pub async fn connections(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    let conn = state.db.get()?;
    let credentials = secrets::get_trading212_credentials();
    let configured = credentials
        .as_ref()
        .map(|creds| !creds.api_key.is_empty())
        .unwrap_or(false);

    let environment = credentials
        .as_ref()
        .map(|creds| creds.environment.clone())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| setting(&conn, "trading212_environment", "live"));

    let masked_key = if configured {
        secrets::mask_secret(credentials.as_ref().map(|creds| creds.api_key.as_str()))
    } else {
        None
    };

    let status = setting(
        &conn,
        "trading212_status",
        if configured { "untested" } else { "disconnected" },
    );

    Ok(Json(json!({
        "trading212": {
            "configured": configured,
            "environment": environment,
            "masked_key": masked_key,
            "status": status,
            "last_checked": setting_opt(&conn, "trading212_last_checked"),
            "error_message": setting_opt(&conn, "trading212_error_message"),
            "account_currency": setting_opt(&conn, "trading212_account_currency"),
        },
        "eodhd": Value::Null,
    })))
}

/// `POST /credentials/trading212`
pub async fn save_credentials(
    State(state): State<AppState>,
    Json(payload): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    let api_key = req_str_min(&payload, "api_key", 1)?;
    let api_secret = opt_str(&payload, "api_secret");
    let environment = opt_pattern(
        &payload,
        "environment",
        &["live", "demo"],
        ENVIRONMENT_PATTERN,
    )?
    .unwrap_or_else(|| "live".to_string());

    secrets::save_trading212_credentials(&api_key, api_secret.as_deref(), &environment);

    let conn = state.db.get()?;
    crate::db::set_setting(&conn, "trading212_status", "untested")?;
    delete_setting(&conn, "trading212_error_message")?;

    Ok(Json(json!({
        "success": true,
        "message": "Trading 212 credentials saved securely.",
        "details": {
            "masked_key": secrets::mask_secret(Some(api_key.as_str())),
            "environment": environment,
        },
    })))
}

/// `POST /credentials/trading212/test`
pub async fn test_credentials(
    State(state): State<AppState>,
    body: axum::body::Bytes,
) -> Result<Json<Value>, ApiError> {
    // FastAPI's request model has a default, so an empty body is allowed.
    let payload = if body.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&body).unwrap_or(Value::Null)
    };
    let provided_key = opt_str(&payload, "api_key").filter(|key| !key.is_empty());
    let provided_secret = opt_str(&payload, "api_secret");
    let environment = opt_pattern(
        &payload,
        "environment",
        &["live", "demo"],
        ENVIRONMENT_PATTERN,
    )?
    .unwrap_or_else(|| "live".to_string());

    let (api_key, api_secret, environment) = match provided_key {
        Some(key) => (key, provided_secret, environment),
        None => {
            let creds = secrets::get_trading212_credentials().ok_or_else(|| {
                ApiError::http(
                    400,
                    "No Trading 212 credentials found to test. Provide keys or save them first.",
                )
            })?;
            (
                creds.api_key,
                Some(creds.api_secret),
                creds.environment,
            )
        }
    };

    let mut client = crate::providers::trading212::Trading212Client::new(
        &api_key,
        api_secret.as_deref(),
        &environment,
    );
    let result = client.test_connection().await;

    let status = result
        .get("status")
        .and_then(|v| v.as_str())
        .unwrap_or("error")
        .to_string();
    let now_iso = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Micros, false);

    let conn = state.db.get()?;
    crate::db::set_setting(&conn, "trading212_last_checked", &now_iso)?;
    crate::db::set_setting(&conn, "trading212_status", &status)?;
    if status == "connected" {
        delete_setting(&conn, "trading212_error_message")?;
        if let Some(currency) = result.get("account_currency").and_then(|v| v.as_str()) {
            crate::db::set_setting(&conn, "trading212_account_currency", currency)?;
        }
    } else {
        let message = result
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("Unknown error");
        crate::db::set_setting(&conn, "trading212_error_message", message)?;
    }

    Ok(Json(result))
}

/// `DELETE /credentials/trading212`
pub async fn delete_credentials(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    secrets::delete_trading212_credentials();

    let conn = state.db.get()?;
    crate::db::set_setting(&conn, "trading212_status", "disconnected")?;
    delete_setting(&conn, "trading212_last_checked")?;
    delete_setting(&conn, "trading212_error_message")?;
    delete_setting(&conn, "trading212_account_currency")?;

    Ok(Json(json!({
        "success": true,
        "message": "Trading 212 credentials disconnected and removed from secure storage.",
        "details": Value::Null,
    })))
}
