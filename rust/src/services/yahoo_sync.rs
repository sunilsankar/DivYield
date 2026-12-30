//! Yahoo Finance enrichment service.
//!
//! Enriches holdings with sector, industry, dividend yield and projects the
//! upcoming expected dividends for the next 12 months.

use std::sync::Arc;

use chrono::{Datelike, Duration, NaiveDate, Utc};
use rusqlite::params;
use serde::{Deserialize, Serialize};

use crate::db::DbPool;
use crate::round::{r2, r4};
use crate::yahoo::YahooClient;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DividendGrowthPeriod {
    pub years_ago: usize,
    pub period_start: String,
    pub period_end: String,
    pub per_share: f64,
    pub growth_percent: Option<f64>,
}

#[derive(Debug, Clone, Default)]
pub struct DividendGrowthStats {
    pub growth_1y: Option<f64>,
    pub growth_5y: Option<f64>,
    pub history: Vec<DividendGrowthPeriod>,
}

fn shift_years_back(date: NaiveDate, years: i32) -> NaiveDate {
    let target_year = date.year() - years;
    let month = date.month();
    let max_day = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            let leap =
                (target_year % 4 == 0 && target_year % 100 != 0) || target_year % 400 == 0;
            if leap { 29 } else { 28 }
        }
        _ => 30,
    };
    NaiveDate::from_ymd_opt(target_year, month, date.day().min(max_day)).unwrap_or(date)
}

fn min_payouts_for_complete_year(dividends: &[(NaiveDate, f64)]) -> usize {
    let mut dates: Vec<NaiveDate> = dividends
        .iter()
        .filter(|(_, amt)| *amt > 0.0)
        .map(|(d, _)| *d)
        .collect();
    dates.sort();
    dates.dedup();
    if dates.len() < 2 {
        return 1;
    }
    let last = dates[dates.len() - 1];
    let avg_diff = if dates.len() >= 4 {
        (last - dates[dates.len() - 4]).num_days() as f64 / 3.0
    } else {
        (last - dates[dates.len() - 2]).num_days() as f64
    };
    if avg_diff < 45.0 {
        9
    } else if avg_diff < 120.0 {
        3
    } else if avg_diff < 240.0 {
        2
    } else {
        1
    }
}

pub fn normalize_annual_per_share(annual_per_share: f64, yahoo_price: f64) -> f64 {
    if yahoo_price > 0.0 && annual_per_share > 0.0 && (annual_per_share / yahoo_price) > 0.5 {
        annual_per_share / 100.0
    } else {
        annual_per_share
    }
}

/// Derive 1-year, 5-year annualized (CAGR), and year-by-year per-share dividend growth
/// from Yahoo's split-adjusted dividend payout history.
pub fn compute_dividend_growth(
    dividends: &[(NaiveDate, f64)],
    today: NaiveDate,
) -> DividendGrowthStats {
    if dividends.is_empty() {
        return DividendGrowthStats::default();
    }

    // Reject stale payers whose latest payout is older than 460 days (~15 months).
    if let Some((last_date, _)) = dividends.iter().filter(|(d, a)| *d <= today && *a > 0.0).max_by_key(|(d, _)| *d) {
        if (today - *last_date).num_days() > 460 {
            return DividendGrowthStats::default();
        }
    } else {
        return DividendGrowthStats::default();
    }

    let valid_history: Vec<(NaiveDate, f64)> = dividends
        .iter()
        .copied()
        .filter(|(d, a)| *d <= today && *a > 0.0)
        .collect();
    let min_count = min_payouts_for_complete_year(&valid_history);

    // 6 trailing 12-month windows give 5 full YoY intervals and a true 5Y CAGR.
    let mut bounds = Vec::with_capacity(6);
    let mut sums = [0.0_f64; 6];
    let mut counts = [0_usize; 6];
    for k in 0..6 {
        let end_d = shift_years_back(today, k as i32);
        let start_d = shift_years_back(today, (k + 1) as i32);
        bounds.push((start_d, end_d));
        for &(d, amt) in &valid_history {
            if d > start_d && d <= end_d {
                sums[k] += amt;
                counts[k] += 1;
            }
        }
    }

    let is_complete = |k: usize| sums[k] > 0.0 && counts[k] >= min_count;
    if sums[0] <= 0.0 {
        return DividendGrowthStats::default();
    }

    let growth_1y = if is_complete(0) && is_complete(1) {
        Some(r2((sums[0] - sums[1]) / sums[1] * 100.0))
    } else {
        None
    };

    let growth_5y = if is_complete(0) && is_complete(5) {
        Some(r2(((sums[0] / sums[5]).powf(1.0 / 5.0) - 1.0) * 100.0))
    } else {
        None
    };

    let mut history = Vec::with_capacity(5);
    for k in 0..5 {
        let (start_d, end_d) = bounds[k];
        let g = if is_complete(k) && is_complete(k + 1) {
            Some(r2((sums[k] - sums[k + 1]) / sums[k + 1] * 100.0))
        } else {
            None
        };
        history.push(DividendGrowthPeriod {
            years_ago: k,
            period_start: start_d.format("%Y-%m-%d").to_string(),
            period_end: end_d.format("%Y-%m-%d").to_string(),
            per_share: r4(sums[k]),
            growth_percent: g,
        });
    }

    DividendGrowthStats {
        growth_1y,
        growth_5y,
        history,
    }
}

pub struct EnrichmentResult {
    pub enriched_count: usize,
    pub projected_events: usize,
}

struct Holding {
    ticker: String,
    external_id: String,
    quantity: f64,
    fx_rate: f64,
    current_price: f64,
    sector: Option<String>,
    industry: Option<String>,
}

struct Enriched {
    ticker: String,
    sector: Option<String>,
    industry: Option<String>,
    dividend_yield: f64,
    annual_dividend: f64,
    payout_frequency: Option<String>,
    has_chart: bool,
    div_growth_1y: Option<f64>,
    div_growth_5y: Option<f64>,
    div_growth_history: Option<String>,
    projected: Vec<(String, f64)>,
}

/// Resolve a Trading 212 ticker to its exact Yahoo Finance ticker.
pub fn resolve_yahoo_symbol(conn: &rusqlite::Connection, ticker: &str) -> String {
    let clean = ticker.trim().to_string();

    if clean.to_uppercase() == "FB" {
        return "META".to_string();
    }

    // 1. Custom user mapping (holdings pass the full T212 id, mappings the short ticker).
    let mut keys = vec![clean.clone()];
    if let Some((first, _)) = clean.split_once('_') {
        if !first.is_empty() {
            keys.push(first.to_string());
        }
    }
    for key in &keys {
        if let Ok(mut stmt) = conn.prepare(
            "SELECT yahoo_ticker FROM instrument_mappings WHERE trading212_ticker = ?;",
        ) {
            if let Ok(Some(value)) = stmt.query_row(params![key], |r| r.get::<_, Option<String>>(0)) {
                if !value.is_empty() {
                    return value.trim().to_string();
                }
            }
        }
    }

    // 2. Already a Yahoo symbol (ASML.AS).
    if clean.contains('.') {
        return clean;
    }

    // 3. Explicit T212 country suffix (AAPL_US_EQ, ASML_NL_EQ).
    let mut clean = clean;
    if clean.contains('_') {
        let parts: Vec<&str> = clean.split('_').collect();
        let base = parts[0];
        if parts.len() >= 2 {
            let suffix = parts[1].to_uppercase();
            let mapped = match suffix.as_str() {
                "US" => Some(base.to_uppercase()),
                "NL" => Some(format!("{base}.AS")),
                "GB" | "UK" => Some(format!("{base}.L")),
                "DE" => Some(format!("{base}.DE")),
                "FR" => Some(format!("{base}.PA")),
                "BE" => Some(format!("{base}.BR")),
                "IT" => Some(format!("{base}.MI")),
                "ES" => Some(format!("{base}.MC")),
                "CH" => Some(format!("{base}.SW")),
                _ => None,
            };
            if let Some(symbol) = mapped {
                return symbol;
            }
        }
        clean = base.to_string();
    }

    // 4. Lowercase trailing exchange letter (ASMLa -> ASML.AS).
    let chars: Vec<char> = clean.chars().collect();
    if chars.len() >= 2 && chars[chars.len() - 1].is_lowercase() {
        let last = chars[chars.len() - 1];
        let base: String = chars[..chars.len() - 1].iter().collect();
        let mapped = match last {
            'd' => Some(format!("{base}.DE")),
            'a' => Some(format!("{base}.AS")),
            'l' => Some(format!("{base}.L")),
            'p' => Some(format!("{base}.PA")),
            'e' => Some(format!("{base}.MC")),
            _ => None,
        };
        if let Some(symbol) = mapped {
            return symbol;
        }
    }

    // 5. Default: strip trailing tags, uppercase.
    clean.split('_').next().unwrap_or(&clean).to_uppercase()
}

/// Enrich all active holdings with Yahoo Finance data.
pub async fn enrich_portfolio(
    pool: &DbPool,
    progress: &mut (dyn FnMut(usize, usize, &str) + Send),
) -> EnrichmentResult {
    let mut holdings: Vec<Holding> = Vec::new();
    {
        let conn = match pool.get() {
            Ok(c) => c,
            Err(_) => return EnrichmentResult { enriched_count: 0, projected_events: 0 },
        };
        let mut stmt = match conn.prepare(
            "SELECT ticker, external_id, quantity, fx_rate, current_price, sector, industry
             FROM holdings WHERE quantity > 0 ORDER BY market_value DESC;",
        ) {
            Ok(s) => s,
            Err(_) => return EnrichmentResult { enriched_count: 0, projected_events: 0 },
        };
        let rows = stmt.query_map([], |r| {
            Ok(Holding {
                ticker: r.get::<_, Option<String>>(0)?.unwrap_or_default(),
                external_id: r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                quantity: r.get::<_, Option<f64>>(2)?.unwrap_or(0.0),
                fx_rate: r.get::<_, Option<f64>>(3)?.unwrap_or(1.0),
                current_price: r.get::<_, Option<f64>>(4)?.unwrap_or(0.0),
                sector: r.get::<_, Option<String>>(5)?,
                industry: r.get::<_, Option<String>>(6)?,
            })
        });
        if let Ok(rows) = rows {
            for row in rows.flatten() {
                holdings.push(row);
            }
        }
    }

    if holdings.is_empty() {
        if let Ok(conn) = pool.get() {
            let _ = conn.execute(
                "DELETE FROM dividend_events WHERE status = 'EXPECTED' AND source = 'YFINANCE';",
                [],
            );
        }
        return EnrichmentResult {
            enriched_count: 0,
            projected_events: 0,
        };
    }

    // Resolve the Yahoo symbol for every holding.
    let mut items: Vec<(Holding, String)> = Vec::new();
    {
        let conn = match pool.get() {
            Ok(c) => c,
            Err(_) => return EnrichmentResult { enriched_count: 0, projected_events: 0 },
        };
        for holding in holdings {
            let lookup = if holding.external_id.is_empty() {
                holding.ticker.clone()
            } else {
                holding.external_id.clone()
            };
            let mut symbol = resolve_yahoo_symbol(&conn, &lookup);
            if symbol.is_empty() || symbol == lookup {
                symbol = resolve_yahoo_symbol(&conn, &holding.ticker);
            }
            items.push((holding, symbol));
        }
    }

    let total = items.len();
    progress(1, total, &format!("Connecting to Yahoo Finance for {total} holdings..."));

    let client = Arc::new(YahooClient::new());
    let today = Utc::now().date_naive();

    // Fetch every holding in parallel; the client paces all requests through
    // one shared limiter, so this only overlaps the network latency.
    const WORKERS: usize = 8;
    let mut chunks: Vec<Vec<(Holding, String)>> = (0..WORKERS).map(|_| Vec::new()).collect();
    for (index, item) in items.into_iter().enumerate() {
        chunks[index % WORKERS].push(item);
    }
    let mut handles = Vec::new();
    for chunk in chunks {
        if chunk.is_empty() {
            continue;
        }
        let client = Arc::clone(&client);
        handles.push(tokio::spawn(async move {
            let mut out = Vec::with_capacity(chunk.len());
            for (holding, symbol) in chunk {
                out.push(enrich_one(&client, &holding, &symbol, today).await);
            }
            out
        }));
    }
    let mut results: Vec<Enriched> = Vec::new();
    for handle in handles {
        if let Ok(mut chunk) = handle.await {
            results.append(&mut chunk);
        }
    }

    // Batch database updates.
    let mut enriched_count = 0usize;
    let mut projected_events_count = 0usize;
    if let Ok(mut conn) = pool.get() {
        let tx = conn.transaction().ok();
        if let Some(tx) = &tx {
            let _ = tx.execute(
                "DELETE FROM dividend_events WHERE status = 'EXPECTED' AND source = 'YFINANCE';",
                [],
            );
        }
        for result in &results {
            let statement = if let Some(tx) = &tx {
                tx.prepare_cached(
                    "UPDATE holdings
                     SET sector = COALESCE(?, sector),
                         industry = COALESCE(?, industry),
                         dividend_yield = CASE WHEN ? > 0 THEN ? ELSE dividend_yield END,
                         annual_dividend = CASE WHEN ? > 0 THEN ? ELSE annual_dividend END,
                         payout_frequency = COALESCE(?, payout_frequency),
                         div_growth_1y = CASE WHEN ? THEN ? ELSE div_growth_1y END,
                         div_growth_5y = CASE WHEN ? THEN ? ELSE div_growth_5y END,
                         div_growth_history = CASE WHEN ? THEN ? ELSE div_growth_history END,
                         updated_at = CURRENT_TIMESTAMP
                     WHERE ticker = ?;",
                )
                .ok()
            } else {
                None
            };
            if let Some(mut stmt) = statement {
                let _ = stmt.execute(params![
                    result.sector,
                    result.industry,
                    result.dividend_yield,
                    result.dividend_yield,
                    result.annual_dividend,
                    result.annual_dividend,
                    result.payout_frequency,
                    result.has_chart,
                    result.div_growth_1y,
                    result.has_chart,
                    result.div_growth_5y,
                    result.has_chart,
                    result.div_growth_history,
                    result.ticker
                ]);
            }
            enriched_count += 1;

            for (date, amount) in &result.projected {
                let ext_id = format!("yf-{}-{}", result.ticker, date);
                let statement = if let Some(tx) = &tx {
                    tx.prepare_cached(
                        "INSERT INTO dividend_events (
                            ticker, payment_date, amount, currency, source, status, external_id, updated_at
                         ) VALUES (?, ?, ?, 'EUR', 'YFINANCE', 'EXPECTED', ?, CURRENT_TIMESTAMP)
                         ON CONFLICT(source, external_id) DO UPDATE SET
                            amount = excluded.amount, payment_date = excluded.payment_date,
                            status = 'EXPECTED', updated_at = CURRENT_TIMESTAMP;",
                    )
                    .ok()
                } else {
                    None
                };
                if let Some(mut stmt) = statement {
                    let _ = stmt.execute(params![
                        result.ticker,
                        date,
                        amount,
                        ext_id
                    ]);
                }
                projected_events_count += 1;
            }
        }
        // Clean up stale past EXPECTED events.
        let today_str = today.format("%Y-%m-%d").to_string();
        if let Some(tx) = &tx {
            let _ = tx.execute(
                "DELETE FROM dividend_events WHERE status = 'EXPECTED' AND payment_date < ?;",
                params![today_str],
            );
        }
        if let Some(tx) = tx {
            let _ = tx.commit();
        }
    }

    progress(
        total,
        total,
        &format!(
            "Completed enrichment: {enriched_count} holdings, {projected_events_count} upcoming dividends"
        ),
    );

    EnrichmentResult {
        enriched_count,
        projected_events: projected_events_count,
    }
}

/// Fetch Yahoo data for one holding and derive its dividend outlook.
async fn enrich_one(
    client: &YahooClient,
    holding: &Holding,
    symbol: &str,
    today: NaiveDate,
) -> Enriched {
    let mut result = Enriched {
        ticker: holding.ticker.clone(),
        sector: None,
        industry: None,
        dividend_yield: 0.0,
        annual_dividend: 0.0,
        payout_frequency: None,
        has_chart: false,
        div_growth_1y: None,
        div_growth_5y: None,
        div_growth_history: None,
        projected: Vec::new(),
    };

    // shortcut: sector/industry are fetched once per holding and reused on later
    // syncs (upgrade to a periodic full refresh if Yahoo reclassifies a sector).
    let known_profile = holding.sector.is_some() && holding.industry.is_some();
    if known_profile {
        result.sector = holding.sector.clone();
        result.industry = holding.industry.clone();
    }

    let chart = client.chart(symbol).await;
    if !known_profile {
        if let Ok(profile) = client.profile(symbol).await {
            result.sector = profile.sector;
            result.industry = profile.industry;
        }
    }
    if let Ok(chart) = chart {
        let yahoo_price = chart.price;
        // Amounts quoted like Yahoo's price are converted with the holding's
        // own price ratio, falling back to the stored fx rate.
        let to_account = |amount: f64| -> f64 {
            if yahoo_price > 0.0 && holding.current_price > 0.0 {
                amount * (holding.current_price / yahoo_price)
            } else {
                amount * holding.fx_rate
            }
        };

        // Trailing 12 months of payouts (Yahoo's forward rate is not
        // exposed by the public chart endpoint).
        let cutoff = today - Duration::days(365);
        let raw_annual_per_share: f64 = chart
            .dividends
            .iter()
            .filter(|(date, _)| *date >= cutoff)
            .map(|(_, amount)| *amount)
            .sum();
        let annual_per_share = normalize_annual_per_share(raw_annual_per_share, yahoo_price);

        let div_yield = if yahoo_price > 0.0 && annual_per_share > 0.0 {
            annual_per_share / yahoo_price * 100.0
        } else {
            0.0
        };
        result.dividend_yield = r2(div_yield);
        result.annual_dividend = r2(to_account(annual_per_share) * holding.quantity);

        let growth = compute_dividend_growth(&chart.dividends, today);
        result.has_chart = true;
        result.div_growth_1y = growth.growth_1y;
        result.div_growth_5y = growth.growth_5y;
        result.div_growth_history = if growth.history.is_empty() {
            None
        } else {
            serde_json::to_string(&growth.history).ok()
        };

        if !chart.dividends.is_empty() {
            let last_date = chart.dividends[chart.dividends.len() - 1].0;
            let mut last_amt = chart.dividends[chart.dividends.len() - 1].1;

            // Payout frequency from the gap between recent payments.
            let (frequency, step_days) = if chart.dividends.len() >= 4 {
                let avg_diff = (last_date - chart.dividends[chart.dividends.len() - 4].0).num_days()
                    as f64
                    / 3.0;
                if avg_diff < 45.0 {
                    ("MONTHLY", 30)
                } else if avg_diff < 120.0 {
                    ("QUARTERLY", 91)
                } else if avg_diff < 240.0 {
                    ("SEMI_ANNUAL", 182)
                } else {
                    ("ANNUAL", 365)
                }
            } else if chart.dividends.len() >= 2 {
                let avg_diff =
                    (last_date - chart.dividends[chart.dividends.len() - 2].0).num_days();
                if avg_diff < 45 {
                    ("MONTHLY", 30)
                } else if avg_diff < 120 {
                    ("QUARTERLY", 91)
                } else if avg_diff < 240 {
                    ("SEMI_ANNUAL", 182)
                } else {
                    ("ANNUAL", 365)
                }
            } else {
                ("QUARTERLY", 91)
            };
            result.payout_frequency = Some(frequency.to_string());

            // Project the upcoming payment dates for the next 365 days.
            let step = Duration::days(step_days);
            let mut projected_dates: Vec<NaiveDate> = Vec::new();
            let mut next_d = last_date + step;
            while next_d < today {
                next_d += step;
            }
            while next_d <= today + Duration::days(365) {
                if projected_dates.is_empty()
                    || (next_d - projected_dates[projected_dates.len() - 1]).num_days() > 20
                {
                    projected_dates.push(next_d);
                }
                next_d += step;
            }

            if yahoo_price > 0.0 && last_amt / yahoo_price > 0.5 {
                last_amt /= 100.0;
            }
            let total_holding_payout = r2(to_account(last_amt) * holding.quantity);
            if total_holding_payout > 0.0 {
                for date in projected_dates {
                    result
                        .projected
                        .push((date.format("%Y-%m-%d").to_string(), total_holding_payout));
                }
            }
        }
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn compute_dividend_growth_calculates_1y_5y_and_yearly_rates() {
        let today = d(2026, 12, 29);
        // 6 years of annual payouts growing ~10% per year: 1.00, 1.10, 1.21, 1.331, 1.4641, 1.61051
        let divs = vec![
            (d(2021, 6, 15), 1.00),
            (d(2022, 6, 15), 1.10),
            (d(2023, 6, 15), 1.21),
            (d(2024, 6, 15), 1.331),
            (d(2025, 6, 15), 1.4641),
            (d(2026, 6, 15), 1.61051),
        ];

        let stats = compute_dividend_growth(&divs, today);
        assert_eq!(stats.growth_1y, Some(10.0));
        assert_eq!(stats.growth_5y, Some(10.0));
        assert_eq!(stats.history.len(), 5);
        for item in &stats.history {
            assert_eq!(item.growth_percent, Some(10.0));
        }
    }

    #[test]
    fn compute_dividend_growth_keeps_missing_history_as_none() {
        let today = d(2026, 12, 29);
        // Only 2 years of history -> 1Y growth exists, 5Y stays None.
        let divs = vec![(d(2025, 6, 15), 1.00), (d(2026, 6, 15), 1.12)];
        let stats = compute_dividend_growth(&divs, today);
        assert_eq!(stats.growth_1y, Some(12.0));
        assert_eq!(stats.growth_5y, None);

        // Stale dividends > 460 days -> None across the board.
        let stale = vec![(d(2024, 6, 15), 1.0), (d(2025, 6, 15), 1.1)];
        let stale_stats = compute_dividend_growth(&stale, today);
        assert_eq!(stale_stats.growth_1y, None);
        assert_eq!(stale_stats.growth_5y, None);
        assert!(stale_stats.history.is_empty());
    }

    #[test]
    fn compute_dividend_growth_ignores_partial_launch_years() {
        let today = d(2026, 12, 30);
        // Monthly ETF: 12 payouts in 2026 & 2025, only 1 payout at end of 2024 launch.
        let mut divs = Vec::new();
        divs.push((d(2024, 12, 2), 1.0));
        for m in 1..=12 {
            divs.push((d(2025, m, 2), 1.0));
            divs.push((d(2026, m, 2), 1.1));
        }
        let stats = compute_dividend_growth(&divs, today);
        assert_eq!(stats.growth_1y, Some(10.0));
        // 1–2Y Ago compares full 2025 (12 payouts) against 1-month launch 2024 (1 payout < 9) -> None.
        assert_eq!(stats.history[1].growth_percent, None);
    }

    #[test]
    fn normalize_annual_per_share_divides_pence_mismatch() {
        // 15871.72 pence vs 243 pence price -> 65.3x (>0.5) => divided by 100
        let normalized = normalize_annual_per_share(15871.72, 243.0);
        assert!((normalized - 158.7172).abs() < 1e-6);
        assert!((normalized / 243.0 * 100.0 - 65.32).abs() < 0.01);
        // Normal yield stays untouched
        assert_eq!(normalize_annual_per_share(2.5, 100.0), 2.5);
    }
}
