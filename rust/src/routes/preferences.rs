use axum::extract::State;
use axum::Json;
use serde_json::{json, Value};

use crate::error::ApiError;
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

    json!({
        "base_currency": base,
        "account_currency": account,
        "account_currency_source": source,
        "supported_base_currencies": SUPPORTED_BASE_CURRENCIES,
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

    let conn = state.db.get()?;
    set_setting(&conn, "base_currency", &currency)?;
    if crate::db::setting_opt(&conn, "account_currency_source").as_deref() != Some("trading212") {
        set_setting(&conn, "account_currency", &currency)?;
        set_setting(&conn, "account_currency_source", "preference")?;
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
