use axum::body::Bytes;
use axum::extract::{RawQuery, State};
use axum::http::header;
use axum::response::Response;
use axum::Json;
use chrono::{Datelike, NaiveDate};
use serde_json::{json, Value};

use crate::error::ApiError;
use crate::routes::body;
use crate::routes::params::Params;
use crate::round::round;

const DATASETS: [&str; 3] = ["holdings", "transactions", "dividends"];
const DATASET_PATTERN: &str = "^(holdings|transactions|dividends)$";

pub async fn list_cash_interest(
    State(state): State<crate::AppState>,
    RawQuery(query): RawQuery,
) -> Result<Json<Value>, ApiError> {
    let params = Params::new(query.as_deref());
    let limit = params.int_range("limit", 1, 500)?.unwrap_or(100);

    let conn = state.db.get()?;
    let mut stmt = conn.prepare(
        "SELECT id, source, period_start, period_end, average_balance, annual_rate, \
         interest_earned, notes, created_at FROM cash_interest ORDER BY period_end DESC LIMIT ?;",
    )?;
    let rows = stmt.query_map(rusqlite::params![limit], |row| {
        Ok(json!({
            "id": row.get::<_, i64>(0)?,
            "source": row.get::<_, Option<String>>(1)?,
            "period_start": row.get::<_, Option<String>>(2)?,
            "period_end": row.get::<_, Option<String>>(3)?,
            "average_balance": row.get::<_, Option<f64>>(4)?.unwrap_or(0.0),
            "annual_rate": row.get::<_, Option<f64>>(5)?.unwrap_or(0.0),
            "interest_earned": row.get::<_, Option<f64>>(6)?.unwrap_or(0.0),
            "notes": row.get::<_, Option<String>>(7)?,
            "created_at": row.get::<_, Option<String>>(8)?,
        }))
    })?;

    let mut periods = Vec::new();
    for row in rows {
        periods.push(row?);
    }
    let total = total_interest_ytd(&conn)?;

    Ok(Json(json!({ "periods": periods, "total_interest_ytd": total })))
}

fn total_interest_ytd(conn: &rusqlite::Connection) -> Result<f64, ApiError> {
    let year = chrono::Local::now().format("%Y").to_string();
    let stored: f64 = conn.query_row(
        "SELECT COALESCE(SUM(interest_earned), 0) FROM cash_interest WHERE strftime('%Y', period_end) = ?;",
        rusqlite::params![year],
        |row| row.get::<_, Option<f64>>(0).map(|value| value.unwrap_or(0.0)),
    )?;
    let transactions: f64 = conn.query_row(
        "SELECT COALESCE(SUM(amount), 0) FROM transactions WHERE type = 'INTEREST' AND strftime('%Y', date) = ?;",
        rusqlite::params![year],
        |row| row.get::<_, Option<f64>>(0).map(|value| value.unwrap_or(0.0)),
    )?;
    Ok(round(stored + transactions, 2))
}

pub async fn estimate_cash_interest(
    State(state): State<crate::AppState>,
    Json(payload): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    let average_balance = body::req_f64(&payload, "average_balance")?;
    let annual_rate_percent = body::req_f64(&payload, "annual_rate_percent")?;
    let source = body::opt_str(&payload, "source")
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "MANUAL".to_string());

    if annual_rate_percent < 0.0 {
        return Err(ApiError::http(400, "annual_rate_percent must be >= 0"));
    }
    if average_balance < 0.0 {
        return Err(ApiError::http(400, "average_balance must be >= 0"));
    }

    let today = chrono::Local::now().date_naive();
    let period_start = match body::opt_str(&payload, "period_start").filter(|v| !v.is_empty()) {
        Some(raw) => parse_date(&raw)
            .ok_or_else(|| ApiError::http(400, "period_start and period_end must be valid dates"))?,
        None => today.with_day(1).expect("valid day"),
    };
    let period_end = match body::opt_str(&payload, "period_end").filter(|v| !v.is_empty()) {
        Some(raw) => parse_date(&raw)
            .ok_or_else(|| ApiError::http(400, "period_start and period_end must be valid dates"))?,
        None => today,
    };
    if period_end < period_start {
        return Err(ApiError::http(
            400,
            "period_end must be on or after period_start",
        ));
    }

    let days = period_end.signed_duration_since(period_start).num_days() + 1;
    let interest = round(
        average_balance * (annual_rate_percent / 100.0) * (days as f64 / 365.0),
        4,
    );

    let conn = state.db.get()?;
    conn.execute(
        "INSERT OR REPLACE INTO cash_interest (source, period_start, period_end, average_balance, \
         annual_rate, interest_earned, notes) VALUES (?, ?, ?, ?, ?, ?, ?);",
        rusqlite::params![
            source,
            period_start.format("%Y-%m-%d").to_string(),
            period_end.format("%Y-%m-%d").to_string(),
            average_balance,
            annual_rate_percent,
            interest,
            body::opt_str(&payload, "notes"),
        ],
    )?;

    Ok(Json(json!({
        "source": source,
        "period_start": period_start.format("%Y-%m-%d").to_string(),
        "period_end": period_end.format("%Y-%m-%d").to_string(),
        "days": days,
        "average_balance": round(average_balance, 2),
        "annual_rate": annual_rate_percent,
        "interest_earned": interest,
        "daily_accrual": if days > 0 { round(interest / days as f64, 6) } else { 0.0 },
    })))
}

pub async fn manual_holding(
    State(state): State<crate::AppState>,
    Json(payload): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    let ticker = body::req_str(&payload, "ticker")?;
    let quantity = body::req_f64(&payload, "quantity")?;
    let average_price = body::req_f64(&payload, "average_price")?;

    if quantity <= 0.0 {
        return Err(ApiError::http(400, "quantity must be > 0"));
    }
    if average_price < 0.0 {
        return Err(ApiError::http(400, "average_price must be >= 0"));
    }

    let name = body::opt_str(&payload, "name").filter(|value| !value.is_empty());
    let currency = body::opt_str(&payload, "currency")
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "EUR".to_string());
    let sector = body::opt_str(&payload, "sector");
    let annual_dividend = body::opt_f64(&payload, "annual_dividend").unwrap_or(0.0);
    let dividend_yield = body::opt_f64(&payload, "dividend_yield").unwrap_or(0.0);
    let payout_frequency = body::opt_str(&payload, "payout_frequency");
    let external_id = body::opt_str(&payload, "external_id");

    let market_value = round(quantity * average_price, 2);
    let ticker_upper = ticker.to_uppercase();
    let name_upper = name.clone().unwrap_or_else(|| ticker_upper.clone());
    let external_id = external_id
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| format!("MANUAL_{ticker}_{}", utc_now()));

    let conn = state.db.get()?;
    conn.execute(
        "INSERT INTO holdings (provider, external_id, ticker, name, quantity, average_price, \
         current_price, market_value, currency, sector, annual_dividend, dividend_yield, \
         payout_frequency, updated_at) VALUES ('MANUAL', ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, \
         CURRENT_TIMESTAMP) ON CONFLICT(provider, external_id) DO UPDATE SET ticker=excluded.ticker, \
         name=excluded.name, quantity=excluded.quantity, average_price=excluded.average_price, \
         current_price=excluded.current_price, market_value=excluded.market_value, \
         currency=excluded.currency, sector=excluded.sector, \
         annual_dividend=excluded.annual_dividend, dividend_yield=excluded.dividend_yield, \
         payout_frequency=excluded.payout_frequency, updated_at=CURRENT_TIMESTAMP;",
        rusqlite::params![
            external_id,
            ticker_upper,
            name_upper,
            quantity,
            average_price,
            average_price,
            market_value,
            currency,
            sector,
            annual_dividend,
            dividend_yield,
            payout_frequency,
        ],
    )?;

    Ok(Json(json!({
        "success": true,
        "message": format!("Manual holding '{ticker_upper}' saved."),
        "details": Value::Null,
    })))
}

pub async fn manual_transaction(
    State(state): State<crate::AppState>,
    Json(payload): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    let tx_type = body::req_str(&payload, "type")?.to_uppercase();
    let amount = body::req_f64(&payload, "amount")?;
    if !matches!(tx_type.as_str(), "BUY" | "SELL" | "DIVIDEND" | "CASH" | "INTEREST") {
        return Err(ApiError::http(
            400,
            "type must be one of ['BUY', 'CASH', 'DIVIDEND', 'INTEREST', 'SELL']",
        ));
    }

    let ticker = body::opt_str(&payload, "ticker")
        .map(|value| value.to_uppercase())
        .filter(|value| !value.is_empty());
    let currency = body::opt_str(&payload, "currency")
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "EUR".to_string());
    let date = body::opt_str(&payload, "date")
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| chrono::Local::now().format("%Y-%m-%d").to_string());
    let quantity = body::opt_f64(&payload, "quantity");
    let price = body::opt_f64(&payload, "price");
    let notes = body::opt_str(&payload, "notes");
    let external_id = body::opt_str(&payload, "external_id")
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| format!("MANUAL_TX_{tx_type}_{}", utc_now()));

    let conn = state.db.get()?;
    conn.execute(
        "INSERT INTO transactions (date, type, ticker, price, quantity, amount, currency, source, \
         external_id, notes) VALUES (?, ?, ?, ?, ?, ?, ?, 'MANUAL', ?, ?) \
         ON CONFLICT(external_id) DO UPDATE SET amount=excluded.amount, notes=excluded.notes, \
         quantity=excluded.quantity, price=excluded.price;",
        rusqlite::params![
            date,
            tx_type,
            ticker,
            price.unwrap_or(0.0),
            quantity.unwrap_or(0.0),
            amount,
            currency,
            external_id,
            notes,
        ],
    )?;

    Ok(Json(json!({
        "success": true,
        "message": format!(
            "Manual {tx_type} transaction saved for {}",
            ticker.clone().unwrap_or_else(|| "cash".to_string())
        ),
        "details": Value::Null,
    })))
}

pub async fn export_csv(
    State(state): State<crate::AppState>,
    RawQuery(query): RawQuery,
) -> Result<Response, ApiError> {
    let params = Params::new(query.as_deref());
    let dataset = params.one_of("dataset", &DATASETS, DATASET_PATTERN)?;
    let dataset = if dataset.is_empty() { "holdings" } else { dataset };

    let conn = state.db.get()?;
    let body = match dataset {
        "holdings" => crate::csv_data::holdings_csv(&conn)?,
        "transactions" => crate::csv_data::transactions_csv(&conn)?,
        _ => crate::csv_data::dividends_csv(&conn)?,
    };

    Ok(Response::builder()
        .header(header::CONTENT_TYPE, "text/csv")
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"divyield_{dataset}.csv\""),
        )
        .body(axum::body::Body::from(body))
        .expect("valid response"))
}

pub async fn import_csv(
    State(state): State<crate::AppState>,
    RawQuery(query): RawQuery,
    payload: Bytes,
) -> Result<Json<Value>, ApiError> {
    let params = Params::new(query.as_deref());
    let dataset = params.one_of("dataset", &DATASETS, DATASET_PATTERN)?;
    let dataset = if dataset.is_empty() { "holdings" } else { dataset };
    let body = String::from_utf8_lossy(&payload).to_string();

    let conn = state.db.get()?;
    let count = match dataset {
        "holdings" => crate::csv_data::import_holdings(&conn, &body),
        "transactions" => crate::csv_data::import_transactions(&conn, &body),
        _ => crate::csv_data::import_dividends(&conn, &body),
    }
    .map_err(|message| ApiError::http(400, message))?;

    Ok(Json(json!({
        "success": true,
        "message": format!("Imported {count} {dataset} record(s)."),
        "details": Value::Null,
    })))
}

/// Parses an ISO date, like Python's `date.fromisoformat`.
fn parse_date(value: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(&value[..value.len().min(10)], "%Y-%m-%d").ok()
}

/// A timestamp like Python's `datetime.utcnow().isoformat()`.
fn utc_now() -> String {
    chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S%.6f").to_string()
}
