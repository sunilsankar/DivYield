//! Yahoo Finance enrichment service.
//!
//! Enriches holdings with sector, industry, dividend yield and projects the
//! upcoming expected dividends for the next 12 months.

use std::sync::Arc;

use chrono::{Duration, NaiveDate, Utc};
use rusqlite::params;

use crate::db::DbPool;
use crate::round::r2;
use crate::yahoo::YahooClient;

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
        let annual_per_share: f64 = chart
            .dividends
            .iter()
            .filter(|(date, _)| *date >= cutoff)
            .map(|(_, amount)| *amount)
            .sum();

        let div_yield = if yahoo_price > 0.0 && annual_per_share > 0.0 {
            let mut y = annual_per_share / yahoo_price * 100.0;
            if y > 50.0 {
                // Dividends in pence against a price in pounds (or similar).
                y /= 100.0;
            }
            y
        } else {
            0.0
        };
        result.dividend_yield = r2(div_yield);
        result.annual_dividend = r2(to_account(annual_per_share) * holding.quantity);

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
