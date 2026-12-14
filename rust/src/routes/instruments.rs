use axum::extract::State;
use axum::Json;
use serde_json::{json, Value};

use crate::error::ApiError;
use crate::providers::trading212::Trading212Client;
use crate::routes::body::{opt_str, req_str_min};
use crate::secrets;
use crate::services::future_investments::{self, Candidate};
use crate::services::yahoo_sync::resolve_yahoo_symbol;
use crate::yahoo::YahooClient;
use crate::AppState;

/// `GET /instruments`
///
/// The Trading 212 instrument catalog (stocks and ETFs) for the dividend
/// candidate discovery of the Android app.
pub async fn instruments(State(_state): State<AppState>) -> Result<Json<Value>, ApiError> {
    let creds = secrets::get_trading212_credentials().ok_or_else(|| {
        ApiError::http(
            400,
            "No Trading 212 credentials found. Save them before fetching instruments.",
        )
    })?;

    let mut client = Trading212Client::new(
        &creds.api_key,
        Some(creds.api_secret.as_str()),
        &creds.environment,
    );
    let items = client
        .get_instruments_metadata()
        .await
        .map_err(|err| ApiError::http(502, format!("Trading 212 request failed: {err}")))?;

    let mut catalog: Vec<Value> = Vec::new();
    for item in items {
        let ticker = item
            .get("ticker")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if ticker.is_empty() {
            continue;
        }
        let instrument_type = item
            .get("type")
            .and_then(|v| v.as_str())
            .unwrap_or("STOCK")
            .to_string();
        if !instrument_type.eq_ignore_ascii_case("STOCK")
            && !instrument_type.eq_ignore_ascii_case("ETF")
        {
            continue;
        }
        catalog.push(json!({
            "ticker": ticker,
            "name": item.get("name").or_else(|| item.get("shortName")).and_then(|v| v.as_str()).unwrap_or(""),
            "type": instrument_type,
            "currency": item.get("currencyCode").and_then(|v| v.as_str()).unwrap_or(""),
        }));
    }

    Ok(Json(json!({
        "instruments": catalog,
        "count": catalog.len(),
    })))
}

/// `POST /instruments/validate`
///
/// Validates one candidate with Yahoo Finance and returns its payout
/// schedule. `valid` is false when the instrument does not pay a reliable
/// dividend.
pub async fn validate_instrument(
    State(state): State<AppState>,
    Json(payload): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    let ticker = req_str_min(&payload, "ticker", 1)?;
    let candidate = Candidate {
        name: opt_str(&payload, "name").unwrap_or_default(),
        instrument_type: opt_str(&payload, "type").unwrap_or_else(|| "STOCK".to_string()),
        currency: opt_str(&payload, "currency").unwrap_or_default(),
        ticker: ticker.clone(),
    };

    let symbol = {
        let conn = state.db.get()?;
        resolve_yahoo_symbol(&conn, &ticker)
    };

    let client = YahooClient::new();
    let today = chrono::Utc::now().date_naive();
    match future_investments::validate_candidate(&client, &candidate, &symbol, today).await {
        Some(validated) => Ok(Json(json!({
            "valid": true,
            "candidate": validated,
        }))),
        None => Ok(Json(json!({
            "valid": false,
            "candidate": Value::Null,
        }))),
    }
}
