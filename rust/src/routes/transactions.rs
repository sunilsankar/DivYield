use axum::extract::{RawQuery, State};
use axum::Json;
use rusqlite::params_from_iter;
use serde::Serialize;

use crate::error::ApiError;
use crate::round::{r2, r4};
use crate::routes::params::Params;
use crate::AppState;

#[derive(Serialize)]
pub struct TransactionItem {
    pub id: i64,
    pub date: String,
    pub ticker: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub quantity: f64,
    pub price: f64,
    pub amount: f64,
    pub fees: f64,
    pub currency: String,
    pub external_id: Option<String>,
    pub source: String,
    pub notes: Option<String>,
    pub synced_at: Option<String>,
}

#[derive(Serialize)]
pub struct TransactionsResponse {
    pub transactions: Vec<TransactionItem>,
    pub total_count: i64,
    pub limit: i64,
    pub offset: i64,
}

pub async fn transactions(
    State(state): State<AppState>,
    RawQuery(raw): RawQuery,
) -> Result<Json<TransactionsResponse>, ApiError> {
    let params = Params::new(raw.as_deref());
    let limit = params.int_range("limit", 1, 200)?.unwrap_or(50);
    let offset = params.int_range("offset", 0, i64::MAX)?.unwrap_or(0);

    let mut conditions: Vec<&str> = Vec::new();
    let mut filters: Vec<String> = Vec::new();

    if let Some(ticker) = params.text("ticker") {
        conditions.push("ticker LIKE ?");
        filters.push(format!("%{ticker}%"));
    }
    if let Some(kind) = params.text("type") {
        conditions.push("type = ?");
        filters.push(kind.to_uppercase());
    }

    let where_clause = if conditions.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", conditions.join(" AND "))
    };

    let conn = state.db.get()?;
    let total_count = conn.query_row(
        &format!("SELECT COUNT(*) as cnt FROM transactions {where_clause};"),
        params_from_iter(filters.iter().map(|value| value.as_str())),
        |row| row.get::<_, i64>(0),
    )?;

    let mut stmt = conn.prepare(&format!(
        "SELECT id, date, ticker, type, quantity, price, amount, fees,
                currency, external_id, source, notes, synced_at
         FROM transactions
         {where_clause}
         ORDER BY date DESC, id DESC
         LIMIT ? OFFSET ?;"
    ))?;

    let mut args: Vec<rusqlite::types::Value> = filters
        .iter()
        .map(|value| rusqlite::types::Value::Text(value.clone()))
        .collect();
    args.push(rusqlite::types::Value::Integer(limit));
    args.push(rusqlite::types::Value::Integer(offset));

    let mut rows = stmt.query(params_from_iter(args))?;

    let mut items = Vec::new();
    while let Some(row) = rows.next()? {
        items.push(TransactionItem {
            id: row.get(0)?,
            date: row.get(1)?,
            // A cash entry may have no ticker; Python would fail validation here.
            ticker: row.get::<_, Option<String>>(2)?.unwrap_or_default(),
            kind: row.get(3)?,
            quantity: r4(row.get::<_, Option<f64>>(4)?.unwrap_or(0.0)),
            price: r4(row.get::<_, Option<f64>>(5)?.unwrap_or(0.0)),
            amount: r2(row.get::<_, Option<f64>>(6)?.unwrap_or(0.0)),
            fees: r2(row.get::<_, Option<f64>>(7)?.unwrap_or(0.0)),
            currency: row
                .get::<_, Option<String>>(8)?
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| "EUR".to_string()),
            external_id: row.get(9)?,
            source: row.get(10)?,
            notes: row.get(11)?,
            synced_at: row.get(12)?,
        });
    }

    Ok(Json(TransactionsResponse {
        transactions: items,
        total_count,
        limit,
        offset,
    }))
}
