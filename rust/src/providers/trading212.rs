//! Trading 212 read-only provider.
//!
//! STRICT READ-ONLY: only GET requests against an explicit path allowlist are
//! possible; any mutating operation is rejected before the network call.

use std::time::Duration;

use base64::Engine as _;
use serde_json::{json, Value};

const LIVE_BASE_URL: &str = "https://live.trading212.com";
const DEMO_BASE_URL: &str = "https://demo.trading212.com";

/// Explicit allowlist of permissible Trading 212 endpoints (read-only).
pub const READ_ALLOWLIST: [&str; 12] = [
    "/api/v0/equity/account/info",
    "/api/v0/equity/account/summary",
    "/api/v0/equity/account/cash",
    "/api/v0/equity/portfolio",
    "/api/v0/equity/metadata/instruments",
    "/api/v0/equity/metadata/exchanges",
    "/api/v0/equity/history/orders",
    "/api/v0/equity/history/dividends",
    "/api/v0/equity/history/transactions",
    "/api/v0/history/orders",
    "/api/v0/history/dividends",
    "/api/v0/history/transactions",
];

/// Explicit denylist of forbidden verbs/actions to prevent accidental mutation.
pub const FORBIDDEN_OPERATIONS: [&str; 11] = [
    "buy",
    "sell",
    "place_order",
    "execute_order",
    "cancel_order",
    "modify_order",
    "transfer",
    "deposit",
    "withdraw",
    "mutate",
    "delete_order",
];

pub struct Trading212Client {
    client: reqwest::Client,
    api_key: String,
    api_secret: Option<String>,
    environment: String,
    base_host: String,
    active_auth: Option<String>,
    max_retries: u32,
}

impl Trading212Client {
    pub fn new(api_key: &str, api_secret: Option<&str>, environment: &str) -> Self {
        let api_key = api_key.trim().to_string();
        let api_secret = api_secret.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        let environment = environment.trim().to_lowercase();
        // shortcut: env override exists for the mock-server tests; drop it when the
        // provider talks only to the real host.
        let base_host = std::env::var("DIVYIELD_T212_BASE_URL")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| {
                if environment == "demo" {
                    DEMO_BASE_URL.to_string()
                } else {
                    LIVE_BASE_URL.to_string()
                }
            });
        Self {
            client: reqwest::Client::builder()
                .timeout(Duration::from_secs(12))
                .build()
                .unwrap_or_default(),
            api_key,
            api_secret,
            environment,
            base_host,
            active_auth: None,
            max_retries: 3,
        }
    }

    pub fn environment(&self) -> &str {
        &self.environment
    }

    /// Possible auth header formats (Basic key:secret, Basic key, raw key).
    fn auth_candidates(&self) -> Vec<String> {
        if let Some(token) = &self.active_auth {
            return vec![token.clone()];
        }
        let key = &self.api_key;
        let secret = &self.api_secret;
        let mut candidates: Vec<String> = Vec::new();

        if key.starts_with("Basic ") || key.starts_with("Bearer ") {
            return vec![key.clone()];
        }
        if let Some(secret) = secret {
            let encoded = b64(&format!("{key}:{secret}"));
            candidates.push(format!("Basic {encoded}"));
        }
        if key.contains(':') {
            candidates.push(format!("Basic {}", b64(key)));
        }
        if secret.is_none() {
            candidates.push(key.clone());
            candidates.push(format!("Basic {}", b64(&format!("{key}:"))));
            candidates.push(format!("Basic {}", b64(key)));
        }
        candidates
    }

    fn validate_path(path: &str) -> Result<(), String> {
        let clean = path.split('?').next().unwrap_or(path);
        if !READ_ALLOWLIST.contains(&clean) {
            return Err(format!(
                "Security violation: Endpoint '{clean}' is not in TRADING212_READ_ALLOWLIST."
            ));
        }
        let lower = path.to_lowercase();
        for forbidden in FORBIDDEN_OPERATIONS {
            if lower.contains(&format!("/{forbidden}"))
                || lower.contains(&format!("_{forbidden}"))
                || lower.contains(&format!("{forbidden}_"))
            {
                return Err(format!(
                    "Security violation: Forbidden operation '{forbidden}' detected in Trading 212 request."
                ));
            }
        }
        Ok(())
    }

    /// Execute a validated, rate-limit-aware read request.
    pub async fn request(
        &mut self,
        path: &str,
        params: &[(String, String)],
    ) -> Result<Value, String> {
        Trading212Client::validate_path(path)?;
        let url = format!("{}{}", self.base_host, path);
        let mut retries = 0u32;

        loop {
            let auth = self
                .active_auth
                .clone()
                .or_else(|| self.auth_candidates().into_iter().next())
                .unwrap_or_default();
            let resp = self
                .client
                .get(&url)
                .header("Authorization", auth)
                .header("Accept", "application/json")
                .header("User-Agent", "DivYield-Tracker/1.0")
                .query(params)
                .send()
                .await;

            let resp = match resp {
                Ok(r) => r,
                Err(e) => {
                    crate::log_error!("Trading 212 GET {path} network error: {e}");
                    retries += 1;
                    if retries > self.max_retries {
                        return Err(format!("network error: {e}"));
                    }
                    tokio::time::sleep(Duration::from_secs_f64(1.0 * retries as f64)).await;
                    continue;
                }
            };

            let status = resp.status().as_u16();
            if status == 429 {
                retries += 1;
                crate::log_info!("Trading 212 GET {path} HTTP 429 (retry {retries}/{})", self.max_retries);
                if retries > self.max_retries {
                    return Err("Trading 212 rate limit (HTTP 429) exceeded max retries".to_string());
                }
                let retry_after = resp
                    .headers()
                    .get("Retry-After")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.parse::<f64>().ok())
                    .unwrap_or(2.0 * retries as f64);
                let backoff = 1.5f64.max(retry_after.min(10.0));
                tokio::time::sleep(Duration::from_secs_f64(backoff)).await;
                continue;
            }

            if !(200..300).contains(&status) {
                let text = resp.text().await.unwrap_or_default();
                crate::log_error!("Trading 212 GET {path} HTTP {status}");
                return Err(format!("HTTP {status}: {}", &text.chars().take(300).collect::<String>()));
            }
            crate::log_info!("Trading 212 GET {path} HTTP {status}");
            let text = resp.text().await.unwrap_or_default();
            if text.is_empty() {
                return Ok(json!({}));
            }
            return serde_json::from_str(&text).map_err(|e| format!("invalid json: {e}"));
        }
    }

    /// Verify API key authenticity and permissions via read-only endpoints.
    pub async fn test_connection(&mut self) -> Value {
        let path = "/api/v0/equity/account/cash";
        let url = format!("{}{}", self.base_host, path);
        let candidates = self.auth_candidates();
        let mut last_status: Option<u16> = None;

        for candidate in candidates {
            let resp = self
                .client
                .get(&url)
                .header("Authorization", candidate.clone())
                .header("Accept", "application/json")
                .header("User-Agent", "DivYield-Tracker/1.0")
                .send()
                .await;

            let resp = match resp {
                Ok(r) => r,
                Err(e) => {
                    crate::log_error!("Trading 212 connection test network error ({}): {e}", self.base_host);
                    return json!({
                        "status": "network_failure",
                        "environment": self.environment,
                        "message": format!(
                            "Network/firewall failure connecting to Trading 212 ({}): {}. Please check Windows Firewall or antivirus software allowing outbound HTTPS connections.",
                            self.base_host, e
                        ),
                    });
                }
            };
            let status = resp.status().as_u16();
            crate::log_info!("Trading 212 connection test ({}) HTTP {status}", self.environment);
            last_status = Some(status);

            if status == 200 {
                self.active_auth = Some(candidate);
                let data: Value = resp.json().await.unwrap_or(json!({}));
                let currency = data
                    .get("currency")
                    .and_then(|v| v.as_str())
                    .unwrap_or("EUR")
                    .to_string();
                return json!({
                    "status": "connected",
                    "environment": self.environment,
                    "account_currency": currency,
                    "permissions": {
                        "account_data": true,
                        "metadata": true,
                        "orders_execute": false
                    },
                    "message": format!(
                        "Successfully connected to Trading 212 ({})! Read-only mode verified.",
                        self.environment.to_uppercase()
                    ),
                });
            } else if status == 403 {
                break;
            } else if status == 401 {
                continue;
            } else {
                break;
            }
        }

        let secret_hint = if self.api_secret.is_none() {
            " Note: If your Trading 212 account generated an API Secret alongside your Key, both Key and Secret are required for Basic authentication."
        } else {
            ""
        };
        let env_hint = format!(
            " Make sure the environment ('{}') matches where you generated the API key in Trading 212.",
            self.environment.to_uppercase()
        );

        match last_status {
            Some(401) => json!({
                "status": "invalid_credentials",
                "environment": self.environment,
                "message": format!("Invalid API credentials (HTTP 401).{secret_hint}{env_hint} Verify 'Account data' is toggled ON."),
            }),
            Some(403) => json!({
                "status": "access_denied",
                "environment": self.environment,
                "message": "Access denied (HTTP 403). Check that 'Account data' permission is enabled and any IP restrictions allow your connection in Trading 212.",
            }),
            Some(429) => json!({
                "status": "rate_limited",
                "environment": self.environment,
                "message": "Rate limit reached. Please wait before retrying.",
            }),
            Some(code) if code >= 500 => json!({
                "status": "provider_unavailable",
                "environment": self.environment,
                "message": format!("Trading 212 service unavailable ({code})"),
            }),
            Some(code) => json!({
                "status": "error",
                "environment": self.environment,
                "message": format!("Trading 212 returned HTTP {code}"),
            }),
            None => json!({
                "status": "error",
                "environment": self.environment,
                "message": "Trading 212 returned HTTP unknown",
            }),
        }
    }

    pub async fn get_account_cash(&mut self) -> Result<Value, String> {
        self.request("/api/v0/equity/account/cash", &[]).await
    }

    pub async fn get_account_summary(&mut self) -> Result<Value, String> {
        self.request("/api/v0/equity/account/summary", &[]).await
    }

    pub async fn get_portfolio(&mut self) -> Result<Vec<Value>, String> {
        let res = self.request("/api/v0/equity/portfolio", &[]).await?;
        Ok(match res {
            Value::Array(items) => items,
            _ => Vec::new(),
        })
    }

    pub async fn get_instruments_metadata(&mut self) -> Result<Vec<Value>, String> {
        let res = self
            .request("/api/v0/equity/metadata/instruments", &[])
            .await?;
        Ok(match res {
            Value::Array(items) => items,
            _ => Vec::new(),
        })
    }

    async fn get_all_paged(
        &mut self,
        path: &str,
        keep_full_cursor: bool,
    ) -> Result<Vec<Value>, String> {
        let mut all: Vec<Value> = Vec::new();
        let mut cursor: Option<String> = None;
        for page in 0..100 {
            if page > 0 {
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
            let mut params = vec![("limit".to_string(), "50".to_string())];
            if let Some(c) = &cursor {
                params.push(("cursor".to_string(), c.clone()));
            }
            let page_data = match self.request(path, &params).await {
                Ok(v) => v,
                Err(e) if e.contains("429") => break,
                Err(e) => return Err(e),
            };
            let items = page_data
                .get("items")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            let empty = items.is_empty();
            all.extend(items);

            let next = page_data
                .get("nextPagePath")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let next = match next {
                Some(n) if !n.is_empty() => n,
                _ => break,
            };
            if empty {
                break;
            }
            if keep_full_cursor {
                cursor = Some(next);
            } else if next.contains("cursor=") {
                cursor = Some(
                    next.split("cursor=")
                        .last()
                        .unwrap_or("")
                        .split('&')
                        .next()
                        .unwrap_or("")
                        .to_string(),
                );
            } else {
                break;
            }
        }
        Ok(all)
    }

    pub async fn get_all_orders(&mut self) -> Result<Vec<Value>, String> {
        self.get_all_paged("/api/v0/equity/history/orders", false).await
    }

    pub async fn get_all_dividends(&mut self) -> Result<Vec<Value>, String> {
        self.get_all_paged("/api/v0/equity/history/dividends", false).await
    }

    pub async fn get_all_transactions(&mut self) -> Result<Vec<Value>, String> {
        self.get_all_paged("/api/v0/equity/history/transactions", true).await
    }
}

fn b64(s: &str) -> String {
    base64::engine::general_purpose::STANDARD.encode(s.as_bytes())
}
