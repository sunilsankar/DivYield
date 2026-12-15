//! Reporting: period-end portfolio statements (monthly/yearly) and the daily
//! snapshot capture that makes future period-end valuations exact.

use chrono::{Datelike, NaiveDate, Utc};
use rusqlite::{params, Connection};
use serde::Serialize;
use std::collections::HashMap;

use crate::error::ApiError;
use crate::round::{r1, r2, r4};

#[derive(Serialize, Clone)]
pub struct ReportHolding {
    pub ticker: String,
    pub name: String,
    pub quantity: f64,
    pub price: f64,
    pub market_value: f64,
    pub sector: String,
    pub currency: String,
}

#[derive(Serialize, Clone)]
pub struct ReportDividend {
    pub ticker: String,
    pub payment_date: String,
    pub amount: f64,
    pub currency: String,
}

#[derive(Serialize, Clone)]
pub struct ReportTransaction {
    pub date: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub ticker: Option<String>,
    pub quantity: f64,
    pub price: f64,
    pub amount: f64,
    pub fees: f64,
    pub currency: String,
    pub notes: Option<String>,
}

#[derive(Serialize, Clone)]
pub struct GroupBreakdown {
    pub name: String,
    pub value: f64,
    pub weight: f64,
    pub holdings: Vec<String>,
}

#[derive(Serialize, Clone)]
pub struct MonthlyDividend {
    pub month: String,
    pub received: f64,
}

#[derive(Serialize, Clone, Default)]
pub struct ReportSummary {
    pub value_at_period_end: f64,
    pub deposits: f64,
    pub withdrawals: f64,
    pub buys: f64,
    pub sells: f64,
    pub fees: f64,
    pub dividends_received: f64,
    pub interest_received: f64,
}

#[derive(Serialize, Clone)]
pub struct ReportDiversification {
    pub by_sector: Vec<GroupBreakdown>,
    pub by_country: Vec<GroupBreakdown>,
    pub top_5_weight: f64,
    pub hhi: f64,
    pub holding_count: i64,
}

#[derive(Serialize, Clone)]
pub struct ReportResponse {
    pub period: String,
    pub period_label: String,
    pub as_of: String,
    /// exact = from a snapshot; approximate = replayed, prices are last trades;
    /// partial = some current holdings have no transaction history to replay.
    pub coverage: String,
    pub missing_history: Vec<String>,
    pub summary: ReportSummary,
    pub dividends: Vec<ReportDividend>,
    pub transactions: Vec<ReportTransaction>,
    pub holdings_at_end: Vec<ReportHolding>,
    pub diversification: ReportDiversification,
    pub monthly_dividends: Vec<MonthlyDividend>,
}

/// Captures today's holdings into `portfolio_snapshots` (one row per holding,
/// one capture per day). Called after a successful sync.
pub fn capture_snapshot(conn: &Connection) -> Result<usize, rusqlite::Error> {
    conn.execute(
        "INSERT OR REPLACE INTO portfolio_snapshots
             (snap_date, ticker, name, quantity, price, market_value, sector, currency)
         SELECT date('now'), ticker, name, quantity, current_price, market_value, sector, currency
         FROM holdings
         WHERE quantity > 0",
        [],
    )
}

/// The same ticker-suffix heuristic the diversification screen uses to map a
/// ticker to a region/country.
pub fn region_for_ticker(ticker: &str) -> &'static str {
    let t = ticker.to_uppercase();
    if t.ends_with("_US_EQ")
        || t.contains(".US")
        || (!t.contains('_')
            && !t.contains('.')
            && t.chars().count() <= 5
            && !t.ends_with('L')
            && !t.ends_with('D')
            && !t.ends_with('A'))
    {
        "United States"
    } else if t.ends_with("_NL_EQ") || t.contains(".AS") || t.ends_with('A') {
        "Netherlands & Euronext"
    } else if t.ends_with("_GB_EQ") || t.contains(".L") || t.ends_with('L') {
        "United Kingdom"
    } else if t.ends_with("_DE_EQ") || t.contains(".DE") || t.ends_with('D') || t.contains(".XETRA") {
        "Germany & DAX"
    } else {
        "International / Other"
    }
}

fn or_default(value: Option<String>, fallback: &str) -> String {
    match value {
        Some(text) if !text.is_empty() => text,
        _ => fallback.to_string(),
    }
}

struct HoldingMeta {
    name: String,
    sector: String,
    currency: String,
    current_price: f64,
    average_price: f64,
}

/// (start, end_exclusive, period_end) date strings for the report period.
/// Period end is the last calendar day of the period.
fn period_bounds(year: i64, month: Option<u32>) -> (String, String, String) {
    match month {
        Some(month) => {
            let start = NaiveDate::from_ymd_opt(year as i32, month, 1).expect("valid month");
            let next = if month == 12 {
                NaiveDate::from_ymd_opt(year as i32 + 1, 1, 1).expect("valid date")
            } else {
                NaiveDate::from_ymd_opt(year as i32, month + 1, 1).expect("valid date")
            };
            let end = next.pred_opt().expect("valid date");
            (
                start.format("%Y-%m-%d").to_string(),
                next.format("%Y-%m-%d").to_string(),
                end.format("%Y-%m-%d").to_string(),
            )
        }
        None => (
            format!("{year:04}-01-01"),
            format!("{:04}-01-01", year + 1),
            format!("{year:04}-12-31"),
        ),
    }
}

pub fn build_report(
    conn: &Connection,
    year: i64,
    month: Option<u32>,
) -> Result<ReportResponse, ApiError> {
    let (start, end_exclusive, period_end) = period_bounds(year, month);
    let period = match month {
        Some(month) => format!("{year:04}-{month:02}"),
        None => format!("{year:04}"),
    };
    let period_label = match month {
        Some(month) => NaiveDate::from_ymd_opt(year as i32, month, 1)
            .map(|date| date.format("%B %Y").to_string())
            .unwrap_or(period.clone()),
        None => format!("{year:04}"),
    };

    // Current holdings metadata (names, sectors, currencies) and prices used
    // as fallbacks for replayed positions.
    let mut stmt = conn.prepare(
        "SELECT ticker, name, sector, currency, current_price, average_price, quantity
         FROM holdings",
    )?;
    let mut rows = stmt.query([])?;
    let mut holdings_meta: HashMap<String, HoldingMeta> = HashMap::new();
    let mut current_positive: Vec<String> = Vec::new();
    while let Some(row) = rows.next()? {
        let ticker = row.get::<_, Option<String>>(0)?.unwrap_or_default();
        let meta = HoldingMeta {
            name: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
            sector: row.get::<_, Option<String>>(2)?.unwrap_or_default(),
            currency: or_default(row.get::<_, Option<String>>(3)?, "EUR"),
            current_price: row.get::<_, Option<f64>>(4)?.unwrap_or(0.0),
            average_price: row.get::<_, Option<f64>>(5)?.unwrap_or(0.0),
        };
        if row.get::<_, Option<f64>>(6)?.unwrap_or(0.0) > 0.0 && !ticker.is_empty() {
            current_positive.push(ticker.to_uppercase());
        }
        holdings_meta.insert(ticker.to_uppercase(), meta);
    }

    // Holdings at period end. Prefer the latest snapshot at or before the
    // period end (exact); otherwise replay BUY/SELL transactions (approximate
    // prices: the last trade at or before period end, falling back to today's
    // stored prices).
    let mut holdings_at_end: Vec<ReportHolding> = Vec::new();
    let mut missing_history: Vec<String> = Vec::new();
    let mut coverage = "approximate";

    let snapshot_holdings = {
        let mut stmt = conn.prepare(
            "SELECT ticker, name, quantity, price, market_value, sector, currency
             FROM portfolio_snapshots
             WHERE snap_date = (SELECT MAX(snap_date) FROM portfolio_snapshots WHERE snap_date <= ?1)",
        )?;
        let mut rows = stmt.query(params![period_end])?;
        let mut items = Vec::new();
        while let Some(row) = rows.next()? {
            let ticker = row.get::<_, Option<String>>(0)?.unwrap_or_default();
            items.push(ReportHolding {
                ticker: ticker.clone(),
                name: or_default(row.get::<_, Option<String>>(1)?, &ticker),
                quantity: row.get::<_, Option<f64>>(2)?.unwrap_or(0.0),
                price: row.get::<_, Option<f64>>(3)?.unwrap_or(0.0),
                market_value: row.get::<_, Option<f64>>(4)?.unwrap_or(0.0),
                sector: row.get::<_, Option<String>>(5)?.unwrap_or_default(),
                currency: or_default(row.get::<_, Option<String>>(6)?, "EUR"),
            });
        }
        items
    };

    if !snapshot_holdings.is_empty() {
        holdings_at_end = snapshot_holdings;
        coverage = "exact";
    } else {
        // Replay: net BUY/SELL quantities up to the period end.
        let mut stmt = conn.prepare(
            "SELECT ticker, SUM(CASE WHEN type = 'BUY' THEN quantity
                                     WHEN type = 'SELL' THEN -quantity
                                     ELSE 0 END) AS qty
             FROM transactions
             WHERE ticker IS NOT NULL AND ticker != ''
               AND type IN ('BUY', 'SELL')
               AND date < ?1
             GROUP BY ticker",
        )?;
        let mut rows = stmt.query(params![end_exclusive])?;
        let mut replayed: HashMap<String, f64> = HashMap::new();
        while let Some(row) = rows.next()? {
            let ticker = row.get::<_, Option<String>>(0)?.unwrap_or_default();
            let qty = row.get::<_, Option<f64>>(1)?.unwrap_or(0.0);
            if qty > 0.0 && !ticker.is_empty() {
                replayed.insert(ticker.to_uppercase(), qty);
            }
        }

        // Last trade price per ticker at or before the period end.
        let mut stmt = conn.prepare(
            "SELECT ticker, price FROM transactions
             WHERE ticker = ?1 AND type IN ('BUY', 'SELL') AND date < ?2
               AND price IS NOT NULL AND price > 0
             ORDER BY date DESC LIMIT 1",
        )?;
        let mut tickers: Vec<String> = replayed.keys().cloned().collect();
        tickers.sort();
        for ticker in &tickers {
            let qty = replayed[ticker];
            let last_trade = stmt
                .query_row(params![ticker, end_exclusive], |row| row.get::<_, Option<f64>>(1))
                .ok()
                .flatten()
                .unwrap_or(0.0);
            let meta = holdings_meta.get(ticker);
            let price = if last_trade > 0.0 {
                last_trade
            } else if let Some(meta) = meta {
                if meta.current_price > 0.0 {
                    meta.current_price
                } else {
                    meta.average_price
                }
            } else {
                0.0
            };
            let (name, sector, currency) = match meta {
                Some(meta) => (
                    or_default(Some(meta.name.clone()), ticker),
                    or_default(Some(meta.sector.clone()), "Unclassified"),
                    meta.currency.clone(),
                ),
                None => (ticker.clone(), "Unclassified".to_string(), "EUR".to_string()),
            };
            holdings_at_end.push(ReportHolding {
                ticker: ticker.clone(),
                name,
                quantity: r4(qty),
                price: r2(price),
                market_value: r2(qty * price),
                sector,
                currency,
            });
        }

        // Current holdings that never appear in the transaction history cannot
        // be reconstructed for past periods; say so instead of inventing them.
        for ticker in &current_positive {
            if !replayed.contains_key(ticker) {
                missing_history.push(ticker.clone());
            }
        }
        if !missing_history.is_empty() {
            coverage = "partial";
        }
    }

    holdings_at_end.sort_by(|a, b| {
        b.market_value
            .partial_cmp(&a.market_value)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    // Diversification from the period-end holdings.
    let total_value: f64 = holdings_at_end.iter().map(|h| h.market_value).sum();
    let mut sector_groups: Vec<GroupBreakdown> = Vec::new();
    let mut country_groups: Vec<GroupBreakdown> = Vec::new();
    for holding in &holdings_at_end {
        let sector = or_default(Some(holding.sector.clone()), "Unclassified");
        match sector_groups.iter_mut().find(|g| g.name == sector) {
            Some(group) => {
                group.value += holding.market_value;
                group.holdings.push(holding.ticker.clone());
            }
            None => sector_groups.push(GroupBreakdown {
                name: sector,
                value: holding.market_value,
                weight: 0.0,
                holdings: vec![holding.ticker.clone()],
            }),
        }
        let country = region_for_ticker(&holding.ticker).to_string();
        match country_groups.iter_mut().find(|g| g.name == country) {
            Some(group) => {
                group.value += holding.market_value;
                group.holdings.push(holding.ticker.clone());
            }
            None => country_groups.push(GroupBreakdown {
                name: country,
                value: holding.market_value,
                weight: 0.0,
                holdings: vec![holding.ticker.clone()],
            }),
        }
    }
    let finish_groups = |groups: &mut Vec<GroupBreakdown>| {
        for group in groups.iter_mut() {
            group.weight = if total_value > 0.0 {
                r2(group.value / total_value * 100.0)
            } else {
                0.0
            };
            group.value = r2(group.value);
            group
                .holdings
                .sort_by(|a, b| b.to_uppercase().partial_cmp(&a.to_uppercase()).unwrap());
        }
        groups.sort_by(|a, b| {
            b.value
                .partial_cmp(&a.value)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
    };
    finish_groups(&mut sector_groups);
    finish_groups(&mut country_groups);

    let weights: Vec<f64> = holdings_at_end
        .iter()
        .map(|h| if total_value > 0.0 { h.market_value / total_value * 100.0 } else { 0.0 })
        .collect();
    let top_5_weight = r2(weights.iter().take(5).sum());
    let hhi = r1(weights.iter().map(|w| w * w).sum());

    // Period transactions.
    let mut transactions = Vec::new();
    let mut summary = ReportSummary::default();
    {
        let mut stmt = conn.prepare(
            "SELECT date, type, ticker, quantity, price, amount, fees, currency, notes
             FROM transactions
             WHERE date >= ?1 AND date < ?2
             ORDER BY date ASC",
        )?;
        let mut rows = stmt.query(params![start, end_exclusive])?;
        while let Some(row) = rows.next()? {
            let kind: String = row.get(1)?;
            let amount = row.get::<_, Option<f64>>(5)?.unwrap_or(0.0);
            let fees = row.get::<_, Option<f64>>(6)?.unwrap_or(0.0);
            match kind.as_str() {
                "DEPOSIT" => summary.deposits += amount,
                "WITHDRAW" => summary.withdrawals += amount,
                "BUY" => summary.buys += amount,
                "SELL" => summary.sells += amount,
                "INTEREST_ON_FREE_CASH" | "LENDING_INTEREST" => {
                    summary.interest_received += amount
                }
                "FEE" => summary.fees += amount,
                _ => {}
            }
            summary.fees += fees;
            transactions.push(ReportTransaction {
                date: row.get::<_, Option<String>>(0)?.unwrap_or_default(),
                kind,
                ticker: row.get::<_, Option<String>>(2)?,
                quantity: row.get::<_, Option<f64>>(3)?.unwrap_or(0.0),
                price: row.get::<_, Option<f64>>(4)?.unwrap_or(0.0),
                amount,
                fees,
                currency: or_default(row.get::<_, Option<String>>(7)?, "EUR"),
                notes: row.get::<_, Option<String>>(8)?,
            });
        }
    }
    summary.value_at_period_end = r2(total_value);
    summary.deposits = r2(summary.deposits);
    summary.withdrawals = r2(summary.withdrawals);
    summary.buys = r2(summary.buys);
    summary.sells = r2(summary.sells);
    summary.fees = r2(summary.fees);
    summary.interest_received = r2(summary.interest_received);

    // Dividends received in the period.
    let mut dividends = Vec::new();
    let mut monthly: HashMap<String, f64> = HashMap::new();
    {
        let mut stmt = conn.prepare(
            "SELECT ticker, payment_date, amount, currency, strftime('%Y-%m', payment_date)
             FROM dividend_events
             WHERE status = 'RECEIVED' AND payment_date >= ?1 AND payment_date < ?2
             ORDER BY payment_date ASC",
        )?;
        let mut rows = stmt.query(params![start, end_exclusive])?;
        while let Some(row) = rows.next()? {
            let amount = row.get::<_, Option<f64>>(2)?.unwrap_or(0.0);
            summary.dividends_received += amount;
            dividends.push(ReportDividend {
                ticker: row.get::<_, Option<String>>(0)?.unwrap_or_default(),
                payment_date: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                amount: r2(amount),
                currency: or_default(row.get::<_, Option<String>>(3)?, "EUR"),
            });
            let ym = row.get::<_, Option<String>>(4)?.unwrap_or_default();
            if !ym.is_empty() {
                *monthly.entry(ym).or_insert(0.0) += amount;
            }
        }
    }
    summary.dividends_received = r2(summary.dividends_received);

    // One entry per calendar month inside the period (for the dividend chart).
    let mut monthly_dividends = Vec::new();
    {
        let mut cursor = NaiveDate::parse_from_str(&start, "%Y-%m-%d").expect("start parses");
        let end_date = NaiveDate::parse_from_str(&end_exclusive, "%Y-%m-%d").expect("end parses");
        while cursor < end_date {
            let key = cursor.format("%Y-%m").to_string();
            monthly_dividends.push(MonthlyDividend {
                month: key.clone(),
                received: r2(*monthly.get(&key).unwrap_or(&0.0)),
            });
            cursor = if cursor.month() == 12 {
                NaiveDate::from_ymd_opt(cursor.year() + 1, 1, 1).expect("valid date")
            } else {
                NaiveDate::from_ymd_opt(cursor.year(), cursor.month() + 1, 1).expect("valid date")
            };
        }
    }

    let holding_count = holdings_at_end.len() as i64;
    Ok(ReportResponse {
        period,
        period_label,
        as_of: Utc::now().to_rfc3339(),
        coverage: coverage.to_string(),
        missing_history,
        summary,
        dividends,
        transactions,
        holdings_at_end,
        diversification: ReportDiversification {
            by_sector: sector_groups,
            by_country: country_groups,
            top_5_weight,
            hhi,
            holding_count,
        },
        monthly_dividends,
    })
}

/// Completed months/years available for reporting, from the earliest stored
/// activity up to the last completed month.
pub fn list_periods(conn: &Connection) -> Result<(Vec<String>, Vec<String>), ApiError> {
    let mut earliest: Option<String> = None;
    for sql in [
        "SELECT MIN(date) FROM transactions",
        "SELECT MIN(payment_date) FROM dividend_events WHERE payment_date IS NOT NULL",
        "SELECT MIN(period_end) FROM cash_interest",
    ] {
        let value: Option<String> = conn
            .query_row(sql, [], |row| row.get(0))
            .ok()
            .flatten()
            .filter(|v: &String| !v.is_empty());
        if let Some(value) = value {
            let prefix = value.chars().take(7).collect::<String>();
            if earliest.as_deref().map(|e| prefix.as_str() < e).unwrap_or(true) {
                earliest = Some(prefix);
            }
        }
    }

    let now = Utc::now().date_naive();
    let last_completed = if now.month() == 1 {
        NaiveDate::from_ymd_opt(now.year() - 1, 12, 1)
    } else {
        NaiveDate::from_ymd_opt(now.year(), now.month() - 1, 1)
    }
    .expect("valid date");

    let start_date = earliest
        .as_deref()
        .and_then(|prefix| NaiveDate::parse_from_str(&format!("{prefix}-01"), "%Y-%m-%d").ok())
        .unwrap_or(last_completed);

    let mut months = Vec::new();
    let mut years = Vec::new();
    let mut cursor = start_date;
    while cursor <= last_completed && months.len() < 600 {
        months.push(cursor.format("%Y-%m").to_string());
        let year = cursor.format("%Y").to_string();
        if !years.contains(&year) {
            years.push(year);
        }
        cursor = if cursor.month() == 12 {
            NaiveDate::from_ymd_opt(cursor.year() + 1, 1, 1).expect("valid date")
        } else {
            NaiveDate::from_ymd_opt(cursor.year(), cursor.month() + 1, 1).expect("valid date")
        };
    }
    Ok((months, years))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_conn() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::init(&conn).unwrap();
        conn
    }

    #[test]
    fn capture_snapshot_stores_positive_holdings_and_replaces_same_day() {
        let conn = test_conn();
        conn.execute(
            "INSERT INTO holdings (provider, external_id, ticker, name, quantity, current_price, market_value, sector, currency)
             VALUES ('T212','h1','AAA','A Corp',10,50,500,'Tech','EUR'),
                    ('T212','h2','BBB','B Corp',0,5,0,'Fin','EUR')",
            [],
        )
        .unwrap();
        assert_eq!(capture_snapshot(&conn).unwrap(), 1);
        conn.execute(
            "UPDATE holdings SET current_price = 55, market_value = 550 WHERE external_id = 'h1'",
            [],
        )
        .unwrap();
        assert_eq!(capture_snapshot(&conn).unwrap(), 1);
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM portfolio_snapshots", [], |r| r.get(0))
            .unwrap();
        let price: f64 = conn
            .query_row(
                "SELECT price FROM portfolio_snapshots WHERE ticker = 'AAA'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 1);
        assert_eq!(price, 55.0);
    }

    #[test]
    fn replay_nets_buys_and_sells_and_flags_missing_history() {
        let conn = test_conn();
        conn.execute_batch(
            "INSERT INTO holdings (provider, external_id, ticker, name, quantity, average_price, current_price, market_value, sector, currency)
             VALUES ('T212','h1','AAA','A Corp',12,100,120,1440,'Tech','EUR'),
                    ('T212','h2','CCC','C Corp',5,10,10,50,'Fin','EUR');
             INSERT INTO transactions (source, external_id, ticker, type, quantity, price, amount, currency, date)
             VALUES ('T212','t1','AAA','BUY',10,100,1000,'EUR','2025-01-10T10:00:00Z'),
                    ('T212','t2','AAA','BUY',5,120,600,'EUR','2025-06-01T10:00:00Z'),
                    ('T212','t3','AAA','SELL',3,130,390,'EUR','2025-09-15T10:00:00Z');",
        )
        .unwrap();

        let report = build_report(&conn, 2025, None).unwrap();
        assert_eq!(report.coverage, "partial");
        assert_eq!(report.missing_history, vec!["CCC"]);
        let aaa = report
            .holdings_at_end
            .iter()
            .find(|h| h.ticker == "AAA")
            .unwrap();
        assert_eq!(aaa.quantity, 12.0);
        assert_eq!(aaa.price, 130.0); // last trade before period end
        assert_eq!(aaa.market_value, 1560.0);
        assert_eq!(report.summary.value_at_period_end, 1560.0);
        assert_eq!(report.summary.buys, 1600.0);
        assert_eq!(report.summary.sells, 390.0);
    }

    #[test]
    fn snapshot_at_or_before_period_end_is_exact() {
        let conn = test_conn();
        conn.execute_batch(
            "INSERT INTO holdings (provider, external_id, ticker, name, quantity, current_price, market_value, sector, currency)
             VALUES ('T212','h1','AAA','A Corp',10,200,2000,'Tech','EUR');
             INSERT INTO portfolio_snapshots (snap_date, ticker, name, quantity, price, market_value, sector, currency)
             VALUES ('2025-12-31','AAA','A Corp',8,250,2000,'Tech','EUR');",
        )
        .unwrap();
        let report = build_report(&conn, 2025, None).unwrap();
        assert_eq!(report.coverage, "exact");
        assert_eq!(report.holdings_at_end.len(), 1);
        assert_eq!(report.holdings_at_end[0].price, 250.0);
        assert_eq!(report.summary.value_at_period_end, 2000.0);
    }

    #[test]
    fn snapshot_after_period_end_falls_back_to_replay() {
        let conn = test_conn();
        conn.execute_batch(
            "INSERT INTO holdings (provider, external_id, ticker, name, quantity, current_price, market_value, sector, currency)
             VALUES ('T212','h1','AAA','A Corp',10,200,2000,'Tech','EUR');
             INSERT INTO transactions (source, external_id, ticker, type, quantity, price, amount, currency, date)
             VALUES ('T212','t1','AAA','BUY',10,100,1000,'EUR','2025-01-10T10:00:00Z');
             INSERT INTO portfolio_snapshots (snap_date, ticker, name, quantity, price, market_value, sector, currency)
             VALUES ('2026-01-05','AAA','A Corp',10,250,2500,'Tech','EUR');",
        )
        .unwrap();
        let report = build_report(&conn, 2025, None).unwrap();
        assert_eq!(report.coverage, "approximate");
        assert_eq!(report.holdings_at_end[0].price, 100.0);
    }

    #[test]
    fn monthly_report_limits_to_the_month_and_aggregates_dividends() {
        let conn = test_conn();
        conn.execute_batch(
            "INSERT INTO transactions (source, external_id, ticker, type, quantity, price, amount, currency, date)
             VALUES ('T212','t1','AAA','BUY',10,100,1000,'EUR','2025-01-10T10:00:00Z'),
                    ('T212','t2','AAA','BUY',5,120,600,'EUR','2025-06-01T10:00:00Z');
             INSERT INTO dividend_events (ticker, amount, currency, payment_date, source, status, external_id)
             VALUES ('AAA',25,'EUR','2025-06-20','TRADING212','RECEIVED','d1'),
                    ('AAA',25,'EUR','2025-07-20','TRADING212','RECEIVED','d2');",
        )
        .unwrap();
        let report = build_report(&conn, 2025, Some(6)).unwrap();
        assert_eq!(report.period, "2025-06");
        assert_eq!(report.holdings_at_end[0].quantity, 15.0);
        assert_eq!(report.summary.buys, 600.0);
        assert_eq!(report.summary.dividends_received, 25.0);
        assert_eq!(report.monthly_dividends.len(), 1);
        assert_eq!(report.monthly_dividends[0].received, 25.0);

        let yearly = build_report(&conn, 2025, None).unwrap();
        assert_eq!(yearly.monthly_dividends.len(), 12);
        assert_eq!(yearly.monthly_dividends[5].received, 25.0); // June
        assert_eq!(yearly.monthly_dividends[6].received, 25.0); // July
        assert_eq!(yearly.summary.dividends_received, 50.0);
    }

    #[test]
    fn period_bounds_cover_leap_years() {
        let (start, end_exclusive, period_end) = period_bounds(2024, None);
        assert_eq!(start, "2024-01-01");
        assert_eq!(end_exclusive, "2025-01-01");
        assert_eq!(period_end, "2024-12-31");
        let (_, _, feb_end) = period_bounds(2024, Some(2));
        assert_eq!(feb_end, "2024-02-29");
        let (_, _, dec_end) = period_bounds(2025, Some(12));
        assert_eq!(dec_end, "2025-12-31");
    }
}
