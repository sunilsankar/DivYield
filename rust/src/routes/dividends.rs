use axum::extract::{RawQuery, State};
use axum::Json;
use rusqlite::params_from_iter;
use rusqlite::types::Value;
use serde::Serialize;

use crate::db;
use crate::error::ApiError;
use crate::round::r2;
use crate::routes::params::Params;
use crate::AppState;

#[derive(Serialize)]
pub struct DividendItem {
    pub id: i64,
    pub ticker: String,
    pub company_name: Option<String>,
    pub declaration_date: Option<String>,
    pub ex_dividend_date: Option<String>,
    pub record_date: Option<String>,
    pub payment_date: Option<String>,
    pub amount: f64,
    pub currency: String,
    pub source: String,
    pub status: String,
    pub external_id: Option<String>,
    pub updated_at: Option<String>,
}

#[derive(Serialize)]
pub struct DividendsResponse {
    pub dividends: Vec<DividendItem>,
    pub total_amount: f64,
    pub currency: String,
    pub count: usize,
}

#[derive(Serialize)]
pub struct CalendarItem {
    pub id: Option<i64>,
    pub ticker: String,
    pub company_name: Option<String>,
    pub date: Option<String>,
    pub ex_date: Option<String>,
    pub payment_date: Option<String>,
    pub amount: f64,
    pub currency: String,
    pub status: String,
    pub source: String,
    pub updated_at: Option<String>,
}

#[derive(Serialize)]
pub struct CalendarResponse {
    pub events: Vec<CalendarItem>,
    pub total_received: f64,
    pub total_expected: f64,
    pub total_amount: f64,
    pub currency: String,
    pub count: usize,
}

const DIVIDEND_COLUMNS: &str = "de.id, de.ticker, de.declaration_date, de.ex_dividend_date, de.record_date,
        de.payment_date, de.amount, de.currency, de.source, de.status, de.external_id, de.updated_at,
        h.name as company_name";

pub async fn received_dividends(
    State(state): State<AppState>,
) -> Result<Json<DividendsResponse>, ApiError> {
    let conn = state.db.get()?;
    let currency = db::setting(&conn, "account_currency", "EUR");

    let mut stmt = conn.prepare(&format!(
        "SELECT {DIVIDEND_COLUMNS}
         FROM dividend_events de
         LEFT JOIN holdings h ON de.ticker = h.ticker
         WHERE de.status = 'RECEIVED'
         ORDER BY de.payment_date DESC, de.id DESC;"
    ))?;

    let mut items = Vec::new();
    let mut total_amount = 0.0f64;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let amount = row.get::<_, Option<f64>>(6)?.unwrap_or(0.0);
        total_amount += amount;
        items.push(dividend_item(&row, amount, &currency)?);
    }

    Ok(Json(DividendsResponse {
        count: items.len(),
        dividends: items,
        total_amount: r2(total_amount),
        currency,
    }))
}

pub async fn expected_dividends(
    State(state): State<AppState>,
) -> Result<Json<DividendsResponse>, ApiError> {
    let conn = state.db.get()?;
    let currency = db::setting(&conn, "account_currency", "EUR");

    let mut stmt = conn.prepare(&format!(
        "SELECT {DIVIDEND_COLUMNS}
         FROM dividend_events de
         LEFT JOIN holdings h ON de.ticker = h.ticker
         WHERE de.status = 'EXPECTED'
         ORDER BY de.payment_date ASC, de.id ASC;"
    ))?;

    let mut items = Vec::new();
    let mut total_amount = 0.0f64;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let amount = row.get::<_, Option<f64>>(6)?.unwrap_or(0.0);
        total_amount += amount;
        items.push(dividend_item(&row, amount, &currency)?);
    }

    Ok(Json(DividendsResponse {
        count: items.len(),
        dividends: items,
        total_amount: r2(total_amount),
        currency,
    }))
}

pub async fn calendar(
    State(state): State<AppState>,
    RawQuery(raw): RawQuery,
) -> Result<Json<CalendarResponse>, ApiError> {
    let params = Params::new(raw.as_deref());
    let year = params.int("year")?;
    let month = params.int_range("month", 1, 12)?;
    let from_date = params.text("from_date").map(str::to_string);
    let to_date = params.text("to_date").map(str::to_string);
    let ticker = params.text("ticker").map(str::to_string);
    let status = params.text("status").map(|value| value.to_uppercase());

    let mut query = format!(
        "SELECT de.id, de.ticker, de.declaration_date, de.ex_dividend_date,
                de.record_date, de.payment_date, de.amount, de.currency,
                de.source, de.status, de.updated_at,
                h.name as company_name
         FROM dividend_events de
         LEFT JOIN holdings h ON de.ticker = h.ticker
         WHERE 1=1"
    );
    let mut filters: Vec<Value> = Vec::new();

    if let Some(status) = status.filter(|value| value == "RECEIVED" || value == "EXPECTED") {
        query.push_str(" AND de.status = ?");
        filters.push(Value::Text(status));
    }
    if let Some(ticker) = ticker {
        query.push_str(" AND de.ticker LIKE ?");
        filters.push(Value::Text(format!("%{}%", ticker.trim().to_uppercase())));
    }
    if let Some(year) = year {
        query.push_str(
            " AND (strftime('%Y', de.payment_date) = ? OR strftime('%Y', de.ex_dividend_date) = ?)",
        );
        filters.push(Value::Text(year.to_string()));
        filters.push(Value::Text(year.to_string()));
    }
    if let Some(month) = month {
        let month = format!("{month:02}");
        query.push_str(
            " AND (strftime('%m', de.payment_date) = ? OR strftime('%m', de.ex_dividend_date) = ?)",
        );
        filters.push(Value::Text(month.clone()));
        filters.push(Value::Text(month));
    }
    if let Some(from_date) = from_date {
        query.push_str(" AND COALESCE(de.payment_date, de.ex_dividend_date) >= ?");
        filters.push(Value::Text(from_date));
    }
    if let Some(to_date) = to_date {
        query.push_str(" AND COALESCE(de.payment_date, de.ex_dividend_date) <= ?");
        filters.push(Value::Text(to_date));
    }
    query.push_str(" ORDER BY COALESCE(de.payment_date, de.ex_dividend_date) ASC, de.id ASC;");

    let conn = state.db.get()?;
    let currency = db::setting(&conn, "account_currency", "EUR");

    let mut stmt = conn.prepare(&query)?;
    let mut rows = stmt.query(params_from_iter(filters))?;

    let mut events = Vec::new();
    let mut total_received = 0.0f64;
    let mut total_expected = 0.0f64;
    while let Some(row) = rows.next()? {
        let amount = row.get::<_, Option<f64>>(6)?.unwrap_or(0.0);
        let status = row
            .get::<_, Option<String>>(9)?
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| "EXPECTED".to_string());
        if status == "RECEIVED" {
            total_received += amount;
        } else {
            total_expected += amount;
        }

        let payment_date = row.get::<_, Option<String>>(5)?;
        let ex_dividend_date = row.get::<_, Option<String>>(3)?;
        let declaration_date = row.get::<_, Option<String>>(2)?;
        let date = payment_date
            .clone()
            .or(ex_dividend_date.clone())
            .or(declaration_date);

        events.push(CalendarItem {
            id: Some(row.get(0)?),
            ticker: row.get(1)?,
            company_name: row
                .get::<_, Option<String>>(11)?
                .filter(|value| !value.is_empty())
                .or(Some(row.get::<_, Option<String>>(1)?.unwrap_or_default())),
            date,
            ex_date: ex_dividend_date,
            payment_date,
            amount: r2(amount),
            currency: row
                .get::<_, Option<String>>(7)?
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| currency.clone()),
            status,
            source: row.get(8)?,
            updated_at: row.get(10)?,
        });
    }

    Ok(Json(CalendarResponse {
        count: events.len(),
        events,
        total_received: r2(total_received),
        total_expected: r2(total_expected),
        total_amount: r2(total_received + total_expected),
        currency,
    }))
}

/// Maps a dividend_events row to the API item shape.
fn dividend_item(
    row: &rusqlite::Row,
    amount: f64,
    currency: &str,
) -> Result<DividendItem, ApiError> {
    let ticker: String = row.get(1)?;
    let company_name = row
        .get::<_, Option<String>>(12)?
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| ticker.clone());

    Ok(DividendItem {
        id: row.get(0)?,
        ticker,
        company_name: Some(company_name),
        declaration_date: row.get(2)?,
        ex_dividend_date: row.get(3)?,
        record_date: row.get(4)?,
        payment_date: row.get(5)?,
        amount: r2(amount),
        currency: row
            .get::<_, Option<String>>(7)?
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| currency.to_string()),
        source: row.get(8)?,
        status: row.get(9)?,
        external_id: row.get(10)?,
        updated_at: row.get(11)?,
    })
}
