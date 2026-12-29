use axum::extract::State;
use axum::Json;
use serde_json::{json, Value};

use crate::config;
use crate::error::ApiError;
use crate::logger;
use crate::routes::body;

const SUPPORTED_BASE_CURRENCIES: [&str; 3] = ["EUR", "USD", "GBP"];

fn current(conn: &rusqlite::Connection) -> Value {
    let base = crate::db::setting_opt(conn, "base_currency")
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "EUR".to_string())
        .to_uppercase();
    let account = crate::db::setting_opt(conn, "account_currency")
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "EUR".to_string())
        .to_uppercase();
    let source = crate::db::setting_opt(conn, "account_currency_source")
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "default".to_string());
    let diagnostics_enabled =
        crate::db::setting_opt(conn, "diagnostics_enabled").as_deref() == Some("true");
    let log_path = config::log_path();
    let log_exists = log_path.is_file();

    json!({
        "base_currency": base,
        "account_currency": account,
        "account_currency_source": source,
        "supported_base_currencies": SUPPORTED_BASE_CURRENCIES,
        "diagnostics_enabled": diagnostics_enabled,
        "log_path": log_path.to_string_lossy().to_string(),
        "log_exists": log_exists,
    })
}

pub async fn get_preferences(State(state): State<crate::AppState>) -> Result<Json<Value>, ApiError> {
    let conn = state.db.get()?;
    Ok(Json(current(&conn)))
}

pub async fn update_preferences(
    State(state): State<crate::AppState>,
    Json(payload): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    let has_base = payload.get("base_currency").is_some();
    let has_diag = payload.get("diagnostics_enabled").is_some();

    if !has_base && !has_diag {
        // Keep FastAPI validation behavior when called without known fields.
        body::req_str(&payload, "base_currency")?;
    }

    let conn = state.db.get()?;

    if has_base {
        let raw = body::req_str(&payload, "base_currency")?;
        let currency = raw.trim().to_uppercase();
        if !SUPPORTED_BASE_CURRENCIES.contains(&currency.as_str()) {
            return Err(ApiError::http(
                400,
                format!(
                    "base_currency must be one of {}",
                    SUPPORTED_BASE_CURRENCIES.join(", ")
                ),
            ));
        }

        set_setting(&conn, "base_currency", &currency)?;
        if crate::db::setting_opt(&conn, "account_currency_source").as_deref() != Some("trading212")
        {
            set_setting(&conn, "account_currency", &currency)?;
            set_setting(&conn, "account_currency_source", "preference")?;
        }
    }

    if has_diag {
        let enabled = match payload.get("diagnostics_enabled") {
            Some(Value::Bool(v)) => *v,
            Some(other) => {
                return Err(ApiError::validation(vec![json!({
                    "type": "bool_type",
                    "loc": ["body", "diagnostics_enabled"],
                    "msg": "Input should be a valid boolean",
                    "input": other,
                })]));
            }
            None => false,
        };
        set_setting(&conn, "diagnostics_enabled", if enabled { "true" } else { "false" })?;
        if let Err(err) = logger::set_enabled(enabled) {
            return Err(ApiError::http(
                500,
                format!("Failed to configure diagnostic log file: {err}"),
            ));
        }
    }

    Ok(Json(current(&conn)))
}

fn set_setting(conn: &rusqlite::Connection, key: &str, value: &str) -> Result<(), ApiError> {
    conn.execute(
        "INSERT INTO settings (key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value;",
        rusqlite::params![key, value],
    )?;
    Ok(())
}
