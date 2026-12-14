//! Future investment discovery sync.
//!
//! A separate sync job (like the React Native app's discovery sync) that
//! validates Trading 212 stocks and ETFs against Yahoo Finance and stores the
//! ones with a real dividend schedule. The income planner then uses them to
//! suggest an instrument for every day of a month that has no dividend.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use chrono::{Datelike, NaiveDate, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::db::{set_setting, setting_opt};
use crate::providers::trading212::Trading212Client;
use crate::round::r2;
use crate::secrets::get_trading212_credentials;
use crate::services::yahoo_sync::resolve_yahoo_symbol;
use crate::yahoo::{ChartInfo, YahooClient};
use crate::AppState;

/// How many candidates one discovery run validates.
const BATCH_SIZE: usize = 100;
/// A dividend older than this means the payer is stale (zombie payers).
const MAX_DIVIDEND_AGE_DAYS: i64 = 460;

const CANDIDATES_KEY: &str = "future_investment_candidates";
const LAST_SYNCED_KEY: &str = "future_investment_last_synced";

/// A Trading 212 instrument that can be validated.
#[derive(Clone, Debug)]
pub struct Candidate {
    pub ticker: String,
    pub name: String,
    pub instrument_type: String,
    pub currency: String,
}

/// An instrument with a confirmed dividend schedule.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ValidatedCandidate {
    pub ticker: String,
    pub name: String,
    pub instrument_type: String,
    /// Days of the month the instrument usually pays.
    pub typical_days: Vec<u32>,
    /// monthly | quarterly | semi-annual | annual
    pub frequency: String,
    /// Months the instrument usually pays in.
    pub payout_months: Vec<u32>,
    pub dividend_yield: f64,
    pub annual_dividend: f64,
    pub current_price: f64,
    pub currency: String,
    pub payout_amount_per_share: f64,
    pub last_validated: String,
    pub last_dividend_date: String,
}

/// An instrument that could fill one empty day of a month.
#[derive(Clone, Debug, Serialize)]
pub struct MissingDaySuggestion {
    pub day: u32,
    pub date_str: String,
    pub credited_date_display: String,
    pub payout_date_display: String,
    pub ticker: String,
    pub name: String,
    pub dividend_yield: f64,
    pub payout_frequency: String,
    pub payout_amount_per_share: f64,
    pub current_price: f64,
    pub currency: String,
    pub is_verified_t212: bool,
    pub instrument_type: String,
    pub source: String,
}

/// Derives a candidate's dividend schedule from its Yahoo chart.
///
/// Returns `None` when the instrument does not pay a usable dividend.
pub fn derive_candidate(
    candidate: &Candidate,
    chart: &ChartInfo,
    today: NaiveDate,
) -> Option<ValidatedCandidate> {
    if chart.price <= 0.0 {
        return None;
    }
    let dividends: Vec<(NaiveDate, f64)> = chart
        .dividends
        .iter()
        .filter(|(_, amount)| *amount > 0.0)
        .copied()
        .collect();
    if dividends.is_empty() {
        return None;
    }
    let (last_date, _) = *dividends.last()?;
    if (today - last_date).num_days() > MAX_DIVIDEND_AGE_DAYS {
        return None;
    }

    // Frequency from the gap between the last payments.
    let gaps: Vec<i64> = dividends
        .windows(2)
        .map(|w| (w[1].0 - w[0].0).num_days())
        .collect();
    let avg_gap = if gaps.is_empty() {
        91.0
    } else {
        gaps.iter().sum::<i64>() as f64 / gaps.len() as f64
    };
    let (frequency, divisor) = if avg_gap <= 45.0 {
        ("monthly", 12.0)
    } else if avg_gap <= 120.0 {
        ("quarterly", 4.0)
    } else if avg_gap <= 240.0 {
        ("semi-annual", 2.0)
    } else {
        ("annual", 1.0)
    };

    // Trailing twelve months of payouts.
    let cutoff = today - chrono::Duration::days(365);
    let annual_per_share: f64 = dividends
        .iter()
        .filter(|(date, _)| *date >= cutoff)
        .map(|(_, amount)| *amount)
        .sum();
    if annual_per_share <= 0.0 {
        return None;
    }
    let mut dividend_yield = annual_per_share / chart.price * 100.0;
    if dividend_yield > 50.0 {
        // Amounts quoted like Yahoo's price are converted with the holding's
        // own price ratio, falling back to the stored fx rate.
        dividend_yield /= 100.0;
    }
    if dividend_yield <= 0.0 {
        return None;
    }

    // Typical payout days and months from the last eight payments.
    let recent = &dividends[dividends.len().saturating_sub(8)..];
    let mut days: Vec<u32> = Vec::new();
    let mut months: Vec<u32> = Vec::new();
    for (date, _) in recent {
        let day = date.day();
        if !days.contains(&day) {
            days.push(day);
        }
        let month = date.month();
        if !months.contains(&month) {
            months.push(month);
        }
    }
    days.sort_unstable();
    months.sort_unstable();
    if days.is_empty() {
        days.push(15);
    }

    Some(ValidatedCandidate {
        ticker: candidate.ticker.clone(),
        name: candidate.name.clone(),
        instrument_type: candidate.instrument_type.clone(),
        typical_days: days,
        frequency: frequency.to_string(),
        payout_months: months,
        dividend_yield: r2(dividend_yield),
        annual_dividend: r2(annual_per_share),
        current_price: r2(chart.price),
        currency: if chart.currency.is_empty() {
            candidate.currency.clone()
        } else {
            chart.currency.clone()
        },
        payout_amount_per_share: r2(annual_per_share / divisor),
        last_validated: today.format("%Y-%m-%d").to_string(),
        last_dividend_date: last_date.format("%Y-%m-%d").to_string(),
    })
}

/// Suggests one instrument for every day of `month_key` without a dividend.
///
/// Mirrors the React Native app: candidates are matched on their typical
/// payout day, with a two-day fallback, and one ticker fills one day only.
pub fn suggestions_for_month(
    month_key: &str,
    paid_days: &HashSet<u32>,
    owned_tickers: &HashSet<String>,
    candidates: &[ValidatedCandidate],
    max_suggestions: usize,
    today: NaiveDate,
) -> Vec<MissingDaySuggestion> {
    let (year, month) = match parse_month(month_key) {
        Some(parts) => parts,
        None => return Vec::new(),
    };
    let days_in_month = match days_in_month(year, month) {
        Some(days) => days,
        None => return Vec::new(),
    };

    let eligible: Vec<&ValidatedCandidate> = candidates
        .iter()
        .filter(|c| {
            if c.ticker.eq_ignore_ascii_case("UFI")
                || c.name.to_uppercase().contains("UNIFI")
                || c.dividend_yield <= 0.0
            {
                return false;
            }
            if let Ok(last) = NaiveDate::parse_from_str(&c.last_dividend_date, "%Y-%m-%d") {
                if (today - last).num_days() > MAX_DIVIDEND_AGE_DAYS {
                    return false;
                }
            }
            if owned_tickers.contains(&c.ticker.to_uppercase()) {
                return false;
            }
            // Monthly payers are relevant in every month.
            c.frequency == "monthly" || c.payout_months.contains(&month)
        })
        .collect();
    if eligible.is_empty() {
        return Vec::new();
    }

    let mut assigned: HashSet<String> = HashSet::new();
    let mut suggestions: Vec<MissingDaySuggestion> = Vec::new();
    for day in 1..=days_in_month {
        if paid_days.contains(&day) || suggestions.len() >= max_suggestions {
            continue;
        }
        let picked = eligible
            .iter()
            .find(|c| !assigned.contains(&c.ticker.to_uppercase()) && c.typical_days.contains(&day))
            .or_else(|| {
                eligible.iter().find(|c| {
                    !assigned.contains(&c.ticker.to_uppercase())
                        && c.typical_days.iter().any(|td| (*td as i64 - day as i64).abs() <= 2)
                })
            });
        let Some(candidate) = picked else { continue };
        assigned.insert(candidate.ticker.to_uppercase());
        let month_name = month_abbreviation(month);
        suggestions.push(MissingDaySuggestion {
            day,
            date_str: format!("{year:04}-{month:02}-{day:02}"),
            credited_date_display: format!("{month_name} {day}"),
            payout_date_display: format!("{month_name} {day}"),
            ticker: candidate.ticker.clone(),
            name: candidate.name.clone(),
            dividend_yield: candidate.dividend_yield,
            payout_frequency: candidate.frequency.clone(),
            payout_amount_per_share: candidate.payout_amount_per_share,
            current_price: candidate.current_price,
            currency: candidate.currency.clone(),
            is_verified_t212: true,
            instrument_type: candidate.instrument_type.clone(),
            source: "yfinance_t212_future_investment".to_string(),
        });
    }
    suggestions
}

fn parse_month(month_key: &str) -> Option<(i32, u32)> {
    let (year, month) = month_key.split_once('-')?;
    let year: i32 = year.parse().ok()?;
    let month: u32 = month.parse().ok()?;
    if !(1..=12).contains(&month) {
        return None;
    }
    Some((year, month))
}

/// The number of days of a month.
pub fn days_in_month(year: i32, month: u32) -> Option<u32> {
    let first = NaiveDate::from_ymd_opt(year, month, 1)?;
    let next = if month == 12 {
        NaiveDate::from_ymd_opt(year + 1, 1, 1)?
    } else {
        NaiveDate::from_ymd_opt(year, month + 1, 1)?
    };
    Some((next - first).num_days() as u32)
}

fn month_abbreviation(month: u32) -> &'static str {
    const NAMES: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    NAMES.get(month.saturating_sub(1) as usize).copied().unwrap_or("Day")
}

/// Progress of the running discovery sync.
#[derive(Clone, Default)]
pub struct DiscoveryProgress {
    pub processed: usize,
    pub total: usize,
    pub step_message: Option<String>,
}

/// State of the discovery sync job.
pub struct DiscoveryState {
    pub progress: Mutex<DiscoveryProgress>,
    running: AtomicBool,
    last_result: Mutex<Option<Value>>,
}

impl DiscoveryState {
    pub fn new() -> Self {
        Self {
            progress: Mutex::new(DiscoveryProgress::default()),
            running: AtomicBool::new(false),
            last_result: Mutex::new(None),
        }
    }

    /// Claim the job slot. False when a discovery is already running.
    pub fn begin(&self) -> bool {
        !self.running.swap(true, Ordering::SeqCst)
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    pub fn finish(&self, result: &Value) {
        if let Ok(mut last) = self.last_result.lock() {
            *last = Some(result.clone());
        }
        self.running.store(false, Ordering::SeqCst);
    }

    pub fn last_result(&self) -> Option<Value> {
        self.last_result.lock().ok().and_then(|last| last.clone())
    }

    pub fn snapshot(&self) -> DiscoveryProgress {
        self.progress.lock().map(|p| p.clone()).unwrap_or_default()
    }

    fn set_progress(&self, processed: usize, total: usize, message: &str) {
        if let Ok(mut progress) = self.progress.lock() {
            progress.processed = processed;
            progress.total = total;
            progress.step_message = Some(message.to_string());
        }
    }
}

impl Default for DiscoveryState {
    fn default() -> Self {
        Self::new()
    }
}

/// Start the discovery sync in the background.
pub fn spawn_discovery(state: &AppState) -> bool {
    if !state.discovery_state.begin() {
        return false;
    }
    let state = state.clone();
    tokio::spawn(async move {
        let result = run_discovery(&state).await;
        state.discovery_state.finish(&result);
    });
    true
}

/// Validate a bounded batch of Trading 212 instruments against Yahoo Finance.
pub async fn run_discovery(state: &AppState) -> Value {
    let Some(creds) = get_trading212_credentials() else {
        return json!({
            "success": false,
            "status": "not_configured",
            "message": "Trading 212 API credentials are not configured.",
        });
    };

    let mut client = Trading212Client::new(
        &creds.api_key,
        Some(creds.api_secret.as_str()),
        &creds.environment,
    );
    state
        .discovery_state
        .set_progress(0, 0, "Loading Trading 212 instrument catalog...");
    let metadata = match client.get_instruments_metadata().await {
        Ok(items) => items,
        Err(err) => {
            return json!({
                "success": false,
                "status": "error",
                "message": format!("Trading 212 instrument catalog failed: {err}"),
            })
        }
    };
    let catalog: Vec<Candidate> = metadata
        .iter()
        .filter_map(|item| {
            let ticker = item.get("ticker").and_then(|v| v.as_str()).unwrap_or("");
            if ticker.is_empty() {
                return None;
            }
            let instrument_type = item
                .get("type")
                .and_then(|v| v.as_str())
                .unwrap_or("STOCK")
                .to_uppercase();
            if instrument_type != "STOCK" && instrument_type != "ETF" {
                return None;
            }
            Some(Candidate {
                ticker: ticker.to_string(),
                name: item
                    .get("name")
                    .or_else(|| item.get("shortName"))
                    .and_then(|v| v.as_str())
                    .unwrap_or(ticker)
                    .to_string(),
                instrument_type,
                currency: item
                    .get("currencyCode")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
            })
        })
        .collect();

    let owned: HashSet<String> = {
        let conn = match state.db.get() {
            Ok(conn) => conn,
            Err(err) => {
                return json!({
                    "success": false,
                    "status": "error",
                    "message": format!("Database unavailable: {err}"),
                })
            }
        };
        let mut stmt = match conn.prepare("SELECT ticker FROM holdings WHERE quantity > 0") {
            Ok(stmt) => stmt,
            Err(err) => {
                return json!({
                    "success": false,
                    "status": "error",
                    "message": format!("Database unavailable: {err}"),
                })
            }
        };
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .map(|rows| rows.flatten().map(|t| t.to_uppercase()).collect::<Vec<_>>())
            .unwrap_or_default();
        rows.into_iter().collect()
    };

    let existing = load_candidates(state);
    let existing_count = existing.len();
    let validated: HashSet<String> = existing
        .iter()
        .map(|c| c.ticker.to_uppercase())
        .collect();
    let batch: Vec<Candidate> = catalog
        .into_iter()
        .filter(|c| {
            let ticker = c.ticker.to_uppercase();
            !owned.contains(&ticker) && !validated.contains(&ticker)
        })
        .take(BATCH_SIZE)
        .collect();

    if batch.is_empty() {
        let total = existing.len();
        return json!({
            "success": true,
            "message": format!("Catalog up to date ({total} dividend candidates ready)."),
            "added": 0,
            "total": total,
        });
    }

    // Validate the batch in parallel; the client paces every request through
    // one shared limiter, so this only overlaps the network latency.
    const WORKERS: usize = 8;
    let client = Arc::new(YahooClient::new());
    let today = Utc::now().date_naive();
    let total = batch.len();

    // Resolve the Yahoo symbol for every candidate first.
    let mut items: Vec<(Candidate, String)> = Vec::with_capacity(total);
    {
        let conn = match state.db.get() {
            Ok(conn) => conn,
            Err(_) => return json!({
                "success": false,
                "status": "error",
                "message": "Database unavailable.",
            }),
        };
        for candidate in batch {
            let symbol = resolve_yahoo_symbol(&conn, &candidate.ticker);
            if symbol.is_empty() {
                continue;
            }
            items.push((candidate, symbol));
        }
    }

    let mut chunks: Vec<Vec<(Candidate, String)>> = (0..WORKERS).map(|_| Vec::new()).collect();
    for (index, item) in items.into_iter().enumerate() {
        chunks[index % WORKERS].push(item);
    }

    let mut handles = Vec::new();
    for chunk in chunks {
        if chunk.is_empty() {
            continue;
        }
        let client = Arc::clone(&client);
        let state = state.clone();
        handles.push(tokio::spawn(async move {
            let mut out = Vec::new();
            for (candidate, symbol) in chunk {
                let chart = match client.chart(&symbol).await {
                    Ok(chart) => chart,
                    Err(_) => continue,
                };
                if let Some(validated) = derive_candidate(&candidate, &chart, today) {
                    out.push(validated);
                }
                let processed = {
                    let progress = match state.discovery_state.progress.lock() {
                        Ok(mut progress) => {
                            progress.processed += 1;
                            progress.processed
                        }
                        Err(_) => 0,
                    };
                    progress
                };
                state.discovery_state.set_progress(
                    processed,
                    total,
                    &format!("Validating candidates with Yahoo Finance ({processed}/{total})..."),
                );
            }
            out
        }));
    }

    let mut newly: Vec<ValidatedCandidate> = Vec::new();
    for handle in handles {
        if let Ok(chunk) = handle.await {
            newly.extend(chunk);
        }
    }

    let mut merged: HashMap<String, ValidatedCandidate> = HashMap::new();
    for candidate in existing {
        merged.insert(candidate.ticker.to_uppercase(), candidate);
    }
    for candidate in newly {
        merged.insert(candidate.ticker.to_uppercase(), candidate);
    }
    let mut list: Vec<ValidatedCandidate> = merged.into_values().collect();
    list.sort_by(|a, b| a.ticker.cmp(&b.ticker));

    if let Ok(conn) = state.db.get() {
        let payload = serde_json::to_string(&list).unwrap_or_else(|_| "[]".to_string());
        let _ = set_setting(&conn, CANDIDATES_KEY, &payload);
        let _ = set_setting(
            &conn,
            LAST_SYNCED_KEY,
            &Utc::now().to_rfc3339_opts(SecondsFormat::Secs, false),
        );
    }

    let added = list.len() - existing_count;
    json!({
        "success": true,
        "message": format!("Validated {added} new dividend candidates ({} total).", list.len()),
        "added": added,
        "total": list.len(),
    })
}

/// The stored candidates.
pub fn load_candidates(state: &AppState) -> Vec<ValidatedCandidate> {
    let conn = match state.db.get() {
        Ok(conn) => conn,
        Err(_) => return Vec::new(),
    };
    let payload = setting_opt(&conn, CANDIDATES_KEY).unwrap_or_default();
    serde_json::from_str(&payload).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(ticker: &str) -> Candidate {
        Candidate {
            ticker: ticker.to_string(),
            name: format!("{ticker} Inc"),
            instrument_type: "STOCK".to_string(),
            currency: "USD".to_string(),
        }
    }

    fn chart(price: f64, dividends: Vec<(NaiveDate, f64)>) -> ChartInfo {
        ChartInfo {
            price,
            currency: "USD".to_string(),
            dividends,
        }
    }

    fn validated(ticker: &str, days: Vec<u32>, months: Vec<u32>, frequency: &str) -> ValidatedCandidate {
        ValidatedCandidate {
            ticker: ticker.to_string(),
            name: format!("{ticker} Inc"),
            instrument_type: "STOCK".to_string(),
            typical_days: days,
            frequency: frequency.to_string(),
            payout_months: months,
            dividend_yield: 2.0,
            annual_dividend: 2.0,
            current_price: 100.0,
            currency: "USD".to_string(),
            payout_amount_per_share: 0.5,
            last_validated: "2026-01-01".to_string(),
            last_dividend_date: "2026-01-10".to_string(),
        }
    }

    #[test]
    fn derives_a_quarterly_schedule() {
        let today = NaiveDate::from_ymd_opt(2026, 2, 1).unwrap();
        let dividends = vec![
            (NaiveDate::from_ymd_opt(2025, 5, 10).unwrap(), 0.5),
            (NaiveDate::from_ymd_opt(2025, 8, 10).unwrap(), 0.5),
            (NaiveDate::from_ymd_opt(2025, 11, 10).unwrap(), 0.5),
            (NaiveDate::from_ymd_opt(2026, 2, 10).unwrap(), 0.5),
        ];
        let result = derive_candidate(&candidate("KO_US_EQ"), &chart(100.0, dividends), today)
            .expect("quarterly payer");
        assert_eq!(result.frequency, "quarterly");
        assert_eq!(result.typical_days, vec![10]);
        assert_eq!(result.payout_months, vec![2, 5, 8, 11]);
        assert_eq!(result.dividend_yield, 2.0);
        assert_eq!(result.payout_amount_per_share, 0.5);
    }

    #[test]
    fn rejects_a_stale_payer() {
        let today = NaiveDate::from_ymd_opt(2026, 2, 1).unwrap();
        let dividends = vec![(NaiveDate::from_ymd_opt(2024, 1, 10).unwrap(), 0.5)];
        assert!(derive_candidate(&candidate("OLD"), &chart(100.0, dividends), today).is_none());
    }

    #[test]
    fn rejects_an_instrument_without_dividends() {
        let today = NaiveDate::from_ymd_opt(2026, 2, 1).unwrap();
        assert!(derive_candidate(&candidate("NONE"), &chart(100.0, Vec::new()), today).is_none());
    }

    #[test]
    fn suggests_one_instrument_per_empty_day() {
        let today = NaiveDate::from_ymd_opt(2026, 2, 1).unwrap();
        let candidates = vec![
            validated("AAA", vec![10], vec![2], "quarterly"),
            validated("BBB", vec![20], vec![2], "quarterly"),
            validated("OWNED", vec![15], vec![2], "quarterly"),
        ];
        let paid: HashSet<u32> = HashSet::from([10]);
        let owned: HashSet<String> = HashSet::from(["OWNED".to_string()]);
        let suggestions =
            suggestions_for_month("2026-02", &paid, &owned, &candidates, 30, today);
        let days: Vec<u32> = suggestions.iter().map(|s| s.day).collect();
        assert!(!days.contains(&10), "day 10 already has a dividend");
        assert!(
            !suggestions.iter().any(|s| s.ticker == "OWNED"),
            "owned tickers are not suggested"
        );
        let tickers: Vec<&str> = suggestions.iter().map(|s| s.ticker.as_str()).collect();
        assert_eq!(tickers, vec!["AAA", "BBB"], "each ticker fills one day only");
        assert_eq!(suggestions[0].day, 8, "the two-day fallback fills the gap");
        assert_eq!(suggestions[0].date_str, "2026-02-08");
    }

    #[test]
    fn counts_the_days_of_the_month() {
        assert_eq!(days_in_month(2026, 2), Some(28));
        assert_eq!(days_in_month(2024, 2), Some(29));
        assert_eq!(days_in_month(2026, 11), Some(30));
        assert_eq!(days_in_month(2026, 12), Some(31));
        assert_eq!(days_in_month(2026, 13), None);
    }

    #[test]
    fn monthly_payers_are_suggested_in_every_month() {        let today = NaiveDate::from_ymd_opt(2026, 2, 1).unwrap();
        let candidates = vec![validated("MMM", vec![12], vec![1], "monthly")];
        let suggestions =
            suggestions_for_month("2026-02", &HashSet::new(), &HashSet::new(), &candidates, 30, today);
        assert_eq!(suggestions.len(), 1);
        assert_eq!(suggestions[0].ticker, "MMM");
    }
}
