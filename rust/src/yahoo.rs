//! Yahoo Finance ingestion provider (read-only).
//!
//! Uses the public chart + search JSON endpoints. No crumb/cookie handshake and
//! no browser impersonation: requests carry an honest DivYield user agent and
//! are paced by a global rate limiter with exponential backoff.

use std::time::Duration;

use chrono::{NaiveDate, TimeZone, Utc};
use serde_json::Value;
use tokio::sync::Mutex;
use tokio::time::Instant;

const USER_AGENT: &str = "DivYield/1.0.1";
const CHART_URL: &str = "https://query1.finance.yahoo.com/v8/finance/chart";
const SEARCH_URL: &str = "https://query1.finance.yahoo.com/v1/finance/search";
/// Minimum gap between two requests (~6 calls/sec).
const RATE_INTERVAL_MS: u64 = 167;

pub struct ChartInfo {
    pub price: f64,
    pub currency: String,
    /// (payment date, amount per share) sorted ascending.
    pub dividends: Vec<(NaiveDate, f64)>,
}

pub struct Profile {
    pub sector: Option<String>,
    pub industry: Option<String>,
}

struct LimiterState {
    last_call: Option<Instant>,
    backoff_until: Option<Instant>,
    consecutive_429: u32,
}

pub struct YahooClient {
    client: reqwest::Client,
    state: Mutex<LimiterState>,
}

impl YahooClient {
    pub fn new() -> Self {
        Self {
            client: reqwest::Client::builder()
                .user_agent(USER_AGENT)
                .timeout(Duration::from_secs(12))
                .build()
                .unwrap_or_default(),
            state: Mutex::new(LimiterState {
                last_call: None,
                backoff_until: None,
                consecutive_429: 0,
            }),
        }
    }

    /// Pace requests and honour a pending 429 backoff.
    async fn acquire(&self) {
        let mut state = self.state.lock().await;
        let now = Instant::now();
        if let Some(until) = state.backoff_until {
            if until > now {
                tokio::time::sleep(until - now).await;
            } else {
                state.backoff_until = None;
            }
        }
        let now = Instant::now();
        if let Some(last) = state.last_call {
            let elapsed = now.duration_since(last);
            let interval = Duration::from_millis(RATE_INTERVAL_MS);
            if elapsed < interval {
                tokio::time::sleep(interval - elapsed).await;
            }
        }
        state.last_call = Some(Instant::now());
    }

    async fn note_429(&self) {
        let mut state = self.state.lock().await;
        state.consecutive_429 += 1;
        let delay = 2f64
            .powi(state.consecutive_429.min(5) as i32)
            .min(30.0);
        state.backoff_until = Some(Instant::now() + Duration::from_secs_f64(delay));
    }

    async fn note_ok(&self) {
        let mut state = self.state.lock().await;
        state.consecutive_429 = 0;
        state.backoff_until = None;
    }

    async fn get_json(&self, url: &str) -> Result<Value, String> {
        self.acquire().await;
        let resp = self
            .client
            .get(url)
            .header("Accept", "application/json")
            .send()
            .await
            .map_err(|e| {
                crate::log_error!("Yahoo Finance GET {url} network error: {e}");
                format!("network error: {e}")
            })?;
        let status = resp.status();
        if status.as_u16() == 429 {
            crate::log_info!("Yahoo Finance GET {url} HTTP 429");
            self.note_429().await;
            return Err("rate limited (HTTP 429)".to_string());
        }
        if !status.is_success() {
            crate::log_error!("Yahoo Finance GET {url} HTTP {}", status.as_u16());
            return Err(format!("HTTP {}", status.as_u16()));
        }
        self.note_ok().await;
        resp.json::<Value>()
            .await
            .map_err(|e| format!("invalid json: {e}"))
    }

    /// Price, currency and the dividend history of a Yahoo symbol.
    pub async fn chart(&self, symbol: &str) -> Result<ChartInfo, String> {
        let url = format!(
            "{CHART_URL}/{}?events=div&range=10y&interval=1mo",
            urlencode(symbol)
        );
        let data = self.get_json(&url).await?;
        let result = data
            .get("chart")
            .and_then(|c| c.get("result"))
            .and_then(|r| r.get(0))
            .ok_or_else(|| "no chart result".to_string())?;
        let meta = result.get("meta").cloned().unwrap_or(Value::Null);
        let price = meta
            .get("regularMarketPrice")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        let currency = meta
            .get("currency")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        let mut dividends: Vec<(NaiveDate, f64)> = Vec::new();
        if let Some(events) = result.get("events").and_then(|e| e.get("dividends")) {
            if let Some(map) = events.as_object() {
                for (_, item) in map {
                    let amount = item.get("amount").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    let epoch = item
                        .get("date")
                        .and_then(|v| v.as_i64())
                        .or_else(|| {
                            item.get("date")
                                .and_then(|v| v.as_str())
                                .and_then(|s| s.parse::<i64>().ok())
                        })
                        .unwrap_or(0);
                    let date = Utc.timestamp_opt(epoch, 0)
                        .single()
                        .map(|dt| dt.date_naive())
                        .unwrap_or_else(|| Utc::now().date_naive());
                    dividends.push((date, amount));
                }
            }
        }
        dividends.sort_by_key(|(d, _)| *d);
        Ok(ChartInfo {
            price,
            currency,
            dividends,
        })
    }

    /// Sector / industry of a Yahoo symbol.
    pub async fn profile(&self, symbol: &str) -> Result<Profile, String> {
        let url = format!(
            "{SEARCH_URL}?q={}&quotesCount=10&newsCount=0&enableFuzzyQuery=false",
            urlencode(symbol)
        );
        let data = self.get_json(&url).await?;
        let quotes = data
            .get("quotes")
            .and_then(|q| q.as_array())
            .cloned()
            .unwrap_or_default();
        let mut fallback: Option<&Value> = None;
        for quote in &quotes {
            let sym = quote.get("symbol").and_then(|v| v.as_str()).unwrap_or("");
            if sym.eq_ignore_ascii_case(symbol) {
                return Ok(Profile {
                    sector: quote
                        .get("sector")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.is_empty())
                        .map(|s| s.to_string()),
                    industry: quote
                        .get("industry")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.is_empty())
                        .map(|s| s.to_string()),
                });
            }
            if fallback.is_none()
                && quote
                    .get("sector")
                    .and_then(|v| v.as_str())
                    .map(|s| !s.is_empty())
                    .unwrap_or(false)
            {
                fallback = Some(quote);
            }
        }
        let quote = fallback.ok_or_else(|| "no quote found".to_string())?;
        Ok(Profile {
            sector: quote
                .get("sector")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string()),
            industry: quote
                .get("industry")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string()),
        })
    }
}

/// Minimal percent-encoding for query/path segments.
fn urlencode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}
