use axum::extract::State;
use axum::Json;
use serde::Serialize;

use crate::db;
use crate::error::ApiError;
use crate::round::{r2, r4};
use crate::AppState;

#[derive(Serialize)]
pub struct PortfolioSummaryResponse {
    pub total_value: f64,
    pub holdings_value: f64,
    pub total_invested: f64,
    pub unrealized_pnl: f64,
    pub unrealized_pnl_percent: f64,
    pub free_cash: f64,
    pub total_cash: f64,
    pub currency: String,
    pub holdings_count: i64,
    pub last_synced: Option<String>,
}

#[derive(Serialize)]
pub struct HoldingItem {
    pub id: i64,
    pub provider: String,
    pub external_id: Option<String>,
    pub ticker: String,
    pub name: String,
    pub isin: Option<String>,
    pub currency: String,
    pub quantity: f64,
    pub average_price: f64,
    pub current_price: f64,
    pub market_value: f64,
    pub unrealized_gain: f64,
    pub unrealized_gain_percent: f64,
    pub updated_at: Option<String>,
    pub sector: Option<String>,
    pub industry: Option<String>,
    pub dividend_yield: Option<f64>,
    pub annual_dividend: Option<f64>,
    pub payout_frequency: Option<String>,
}

#[derive(Serialize)]
pub struct HoldingsResponse {
    pub holdings: Vec<HoldingItem>,
    pub count: usize,
    pub total_market_value: f64,
    pub currency: String,
}

pub async fn portfolio(
    State(state): State<AppState>,
) -> Result<Json<PortfolioSummaryResponse>, ApiError> {
    let conn = state.db.get()?;
    let currency = db::setting(&conn, "account_currency", "EUR");
    let free_cash = db::setting_f64(&conn, "account_free_cash", 0.0);
    let total_cash = db::setting_f64(&conn, "account_total_cash", 0.0);
    let last_synced = db::setting_opt(&conn, "trading212_last_synced");

    let (holdings_count, holdings_val, invested_val) = conn.query_row(
        "SELECT COUNT(*) as count,
                COALESCE(SUM(market_value), 0.0) as total_market_value,
                COALESCE(SUM(quantity * average_price), 0.0) as total_invested
         FROM holdings
         WHERE quantity > 0;",
        [],
        |row| Ok((row.get::<_, i64>(0)?, row.get::<_, f64>(1)?, row.get::<_, f64>(2)?)),
    )?;

    let unrealized_pnl = holdings_val - invested_val;
    let unrealized_pnl_percent = if invested_val > 0.0 {
        unrealized_pnl / invested_val * 100.0
    } else {
        0.0
    };
    // ponytail: T212 cash.total is authoritative account valuation (cash + investments).
    // If present, use total_cash directly for portfolio total to match broker app.
    let total_portfolio_value = if total_cash > 0.0 {
        total_cash
    } else {
        holdings_val + free_cash
    };

    Ok(Json(PortfolioSummaryResponse {
        total_value: r2(total_portfolio_value),
        holdings_value: r2(holdings_val),
        total_invested: r2(invested_val),
        unrealized_pnl: r2(unrealized_pnl),
        unrealized_pnl_percent: r2(unrealized_pnl_percent),
        free_cash: r2(free_cash),
        total_cash: r2(total_cash),
        currency,
        holdings_count,
        last_synced,
    }))
}

pub async fn holdings(State(state): State<AppState>) -> Result<Json<HoldingsResponse>, ApiError> {
    let conn = state.db.get()?;
    let currency = db::setting(&conn, "account_currency", "EUR");

    let mut stmt = conn.prepare(
        "SELECT id, provider, external_id, ticker, name, isin, currency,
                quantity, average_price, current_price, market_value, updated_at,
                sector, industry, dividend_yield, annual_dividend, payout_frequency
         FROM holdings
         WHERE quantity > 0
         ORDER BY market_value DESC;",
    )?;

    let mut items = Vec::new();
    let mut total_market_val = 0.0f64;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let ticker: String = row.get::<_, Option<String>>(3)?.unwrap_or_default();
        let name: String = row
            .get::<_, Option<String>>(4)?
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| ticker.clone());

        let qty = row.get::<_, Option<f64>>(7)?.unwrap_or(0.0);
        let avg = row.get::<_, Option<f64>>(8)?.unwrap_or(0.0);
        let cur = row.get::<_, Option<f64>>(9)?.unwrap_or(0.0);
        let market_value = match row.get::<_, Option<f64>>(10)? {
            Some(value) if value != 0.0 => value,
            _ => qty * cur,
        };
        total_market_val += market_value;

        let invested = qty * avg;
        let gain = market_value - invested;
        let gain_percent = if invested > 0.0 {
            gain / invested * 100.0
        } else {
            0.0
        };

        items.push(HoldingItem {
            id: row.get(0)?,
            provider: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
            external_id: row.get(2)?,
            ticker,
            name,
            isin: row.get(5)?,
            currency: row
                .get::<_, Option<String>>(6)?
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| currency.clone()),
            quantity: r4(qty),
            average_price: r4(avg),
            current_price: r4(cur),
            market_value: r2(market_value),
            unrealized_gain: r2(gain),
            unrealized_gain_percent: r2(gain_percent),
            updated_at: row.get(11)?,
            sector: row.get(12)?,
            industry: row.get(13)?,
            dividend_yield: row.get(14)?,
            annual_dividend: row.get(15)?,
            payout_frequency: row.get(16)?,
        });
    }

    Ok(Json(HoldingsResponse {
        count: items.len(),
        holdings: items,
        total_market_value: r2(total_market_val),
        currency,
    }))
}
