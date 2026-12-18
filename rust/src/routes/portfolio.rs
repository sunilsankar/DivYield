use axum::extract::State;
use axum::Json;
use serde::Serialize;

use crate::db;
use crate::error::ApiError;
use crate::round::{r2, r4};
use crate::AppState;

/// A position that was opened and closed again: it no longer shows up in
/// /holdings (which only lists open positions) but its cost and realised
/// result are still derivable from the transaction history.
///
/// The realised result is `None` when the sell side has no usable price:
/// the source data is then incomplete and must not be guessed.
#[derive(Serialize)]
pub struct ClosedPosition {
    pub ticker: String,
    pub name: String,
    pub shares: f64,
    pub average_buy_price: f64,
    pub average_sell_price: Option<f64>,
    pub cost_basis: f64,
    pub realized_pnl: Option<f64>,
    pub realized_pnl_percent: Option<f64>,
    pub currency: String,
    pub closed_at: Option<String>,
}

#[derive(Serialize)]
pub struct ClosedPositionsResponse {
    pub positions: Vec<ClosedPosition>,
    pub count: usize,
}

/// Closed positions are not stored anywhere: they are derived from the
/// BUY/SELL transaction history. A ticker counts as closed when the sold
/// quantity covers everything that was bought.
pub async fn closed_positions(
    State(state): State<AppState>,
) -> Result<Json<ClosedPositionsResponse>, ApiError> {
    let conn = state.db.get()?;
    let currency = db::setting(&conn, "account_currency", "EUR");

    // Names are only known for tickers that are (or were) in the holdings
    // table; fall back to the ticker itself.
    let mut names = std::collections::HashMap::new();
    let mut name_stmt = conn.prepare("SELECT ticker, name FROM holdings;")?;
    let mut name_rows = name_stmt.query([])?;
    while let Some(row) = name_rows.next()? {
        names.insert(row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?);
    }

    let mut stmt = conn.prepare(
        "WITH agg AS (
             SELECT ticker,
                    SUM(CASE WHEN type = 'BUY' THEN quantity ELSE 0 END) AS bought,
                    SUM(CASE WHEN type = 'SELL' THEN quantity ELSE 0 END) AS sold,
                    SUM(CASE WHEN type = 'BUY' THEN quantity * price ELSE 0 END) AS buy_cost,
                    SUM(CASE WHEN type = 'SELL' THEN quantity * price ELSE 0 END) AS sell_value,
                    SUM(CASE WHEN type = 'SELL' AND (price IS NULL OR price = 0) THEN 1 ELSE 0 END)
                        AS unknown_prices,
                    MAX(CASE WHEN type = 'SELL' THEN date END) AS closed_at
             FROM transactions
             WHERE type IN ('BUY', 'SELL')
               AND ticker IS NOT NULL AND ticker != ''
             GROUP BY ticker
         )
         SELECT ticker, bought, sold, buy_cost, sell_value, unknown_prices, closed_at
         FROM agg
         WHERE bought > 0 AND sold >= bought
         ORDER BY closed_at DESC;",
    )?;

    let mut positions = Vec::new();
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let ticker: String = row.get(0)?;
        let bought: f64 = row.get::<_, Option<f64>>(1)?.unwrap_or(0.0);
        let sold: f64 = row.get::<_, Option<f64>>(2)?.unwrap_or(0.0);
        let buy_cost: f64 = row.get::<_, Option<f64>>(3)?.unwrap_or(0.0);
        let sell_value: f64 = row.get::<_, Option<f64>>(4)?.unwrap_or(0.0);
        let unknown_prices: i64 = row.get::<_, Option<i64>>(5)?.unwrap_or(0);
        let closed_at: Option<String> = row.get(6)?;

        let cost_basis = buy_cost;
        // Without a price on every sell the realised result is unknown.
        let realized = if unknown_prices > 0 {
            None
        } else {
            let pnl = sell_value - buy_cost;
            Some((
                r2(pnl),
                r2(if cost_basis > 0.0 {
                    pnl / cost_basis * 100.0
                } else {
                    0.0
                }),
            ))
        };

        positions.push(ClosedPosition {
            name: names
                .get(&ticker)
                .and_then(|value| value.clone())
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| ticker.clone()),
            ticker,
            shares: r4(bought - sold),
            average_buy_price: r4(if bought > 0.0 { buy_cost / bought } else { 0.0 }),
            average_sell_price: if unknown_prices > 0 {
                None
            } else {
                Some(r4(if sold > 0.0 { sell_value / sold } else { 0.0 }))
            },
            cost_basis: r2(cost_basis),
            realized_pnl: realized.map(|(pnl, _)| pnl),
            realized_pnl_percent: realized.map(|(_, percent)| percent),
            currency: currency.clone(),
            closed_at,
        });
    }

    Ok(Json(ClosedPositionsResponse {
        count: positions.len(),
        positions,
    }))
}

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
