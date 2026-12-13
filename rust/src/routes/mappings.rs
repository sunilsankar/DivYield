use axum::extract::{Path, State};
use axum::Json;
use serde_json::{json, Value};

use crate::error::ApiError;
use crate::routes::body;

pub async fn list_mappings(State(state): State<crate::AppState>) -> Result<Json<Value>, ApiError> {
    let conn = state.db.get()?;
    let mut stmt = conn.prepare(
        "SELECT id, trading212_ticker, yahoo_ticker, confidence, updated_at \
         FROM instrument_mappings ORDER BY trading212_ticker ASC;",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(json!({
            "id": row.get::<_, i64>(0)?,
            "trading212_ticker": row.get::<_, String>(1)?,
            "yahoo_ticker": row.get::<_, String>(2)?,
            "confidence": row.get::<_, Option<String>>(3)?.unwrap_or_else(|| "AUTO".to_string()),
            "updated_at": row.get::<_, Option<String>>(4)?,
        }))
    })?;

    let mut mappings = Vec::new();
    for row in rows {
        mappings.push(row?);
    }
    let count = mappings.len();
    Ok(Json(json!({ "mappings": mappings, "count": count })))
}

pub async fn create_mapping(
    State(state): State<crate::AppState>,
    Json(payload): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    let t212_ticker = body::req_str(&payload, "trading212_ticker")?
        .trim()
        .to_uppercase();
    let yahoo_ticker = body::req_str(&payload, "yahoo_ticker")?.trim().to_uppercase();

    if t212_ticker.is_empty() || yahoo_ticker.is_empty() {
        return Err(ApiError::http(
            400,
            "Both trading212_ticker and yahoo_ticker are required.",
        ));
    }

    let conn = state.db.get()?;
    conn.execute(
        "INSERT INTO instrument_mappings (trading212_ticker, yahoo_ticker, confidence, updated_at) \
         VALUES (?, ?, 'MANUAL', CURRENT_TIMESTAMP) \
         ON CONFLICT(trading212_ticker) DO UPDATE SET \
             yahoo_ticker = excluded.yahoo_ticker, confidence = 'MANUAL', updated_at = CURRENT_TIMESTAMP;",
        rusqlite::params![t212_ticker, yahoo_ticker],
    )?;

    Ok(Json(json!({
        "success": true,
        "message": format!("Mapped {t212_ticker} to {yahoo_ticker} (MANUAL)"),
        "details": Value::Null,
    })))
}

pub async fn delete_mapping(
    State(state): State<crate::AppState>,
    Path(mapping_id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let conn = state.db.get()?;
    let deleted = conn.execute(
        "DELETE FROM instrument_mappings WHERE id = ?;",
        rusqlite::params![mapping_id],
    )?;
    if deleted == 0 {
        return Err(ApiError::http(404, "Mapping not found."));
    }

    Ok(Json(json!({
        "success": true,
        "message": format!("Mapping {mapping_id} deleted successfully."),
        "details": Value::Null,
    })))
}

/// `POST /enrich` - trigger Yahoo Finance enrichment and dividend projections.
pub async fn trigger_enrichment(
    State(state): State<crate::AppState>,
) -> Result<Json<Value>, ApiError> {
    let mut progress = |_step: usize, _total: usize, _message: &str| {};
    let result = crate::services::yahoo_sync::enrich_portfolio(&state.db, &mut progress).await;

    Ok(Json(json!({
        "success": true,
        "message": format!(
            "Enriched {} holdings and projected {} upcoming dividends.",
            result.enriched_count, result.projected_events
        ),
        "details": Value::Null,
    })))
}
