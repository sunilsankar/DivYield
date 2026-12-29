use axum::extract::{RawQuery, State};
use axum::Json;
use chrono::{SecondsFormat, Utc};
use serde::Serialize;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::routes::params::Params;
use crate::{config, AppState};

const RELEASES_URL: &str = "https://api.github.com/repos/sunilsankar/DivYield/releases?per_page=5";
const TAGS_URL: &str = "https://api.github.com/repos/sunilsankar/DivYield/tags?per_page=5";
const CACHE_TTL_SECONDS: f64 = 3600.0;

#[derive(Serialize, Clone)]
pub struct UpdateCheckResponse {
    pub current_version: String,
    pub latest_version: Option<String>,
    pub update_available: bool,
    pub release_url: Option<String>,
    pub release_name: Option<String>,
    pub download_url: Option<String>,
}

static UPDATE_CACHE: OnceLock<Mutex<Option<(UpdateCheckResponse, f64)>>> = OnceLock::new();

fn cache() -> &'static Mutex<Option<(UpdateCheckResponse, f64)>> {
    UPDATE_CACHE.get_or_init(|| Mutex::new(None))
}


#[derive(Serialize)]
pub struct HealthResponse {
    pub status: String,
    pub app: String,
    pub version: String,
    pub database: String,
    pub timestamp: String,
    pub log_path: String,
    pub diagnostics_enabled: bool,
    pub log_exists: bool,
}

pub async fn health(State(state): State<AppState>) -> Json<HealthResponse> {
    let (database, diagnostics_enabled) = match state.db.get() {
        Ok(conn) => {
            let db_status = match conn.query_row("SELECT 1", [], |_| Ok(())) {
                Ok(_) => "ok".to_string(),
                Err(err) => format!("error: {err}"),
            };
            let diag = crate::db::setting_opt(&conn, "diagnostics_enabled").as_deref() == Some("true");
            (db_status, diag)
        }
        Err(err) => (format!("error: {err}"), false),
    };
    let log_path = config::log_path();
    let log_exists = log_path.is_file();

    Json(HealthResponse {
        status: if database == "ok" { "ok" } else { "degraded" }.to_string(),
        app: config::APP_NAME.to_string(),
        version: config::APP_VERSION.to_string(),
        database,
        // "+00:00" offset (not "Z") to match the Python backend's isoformat output.
        timestamp: Utc::now().to_rfc3339_opts(SecondsFormat::Micros, false),
        log_path: log_path.to_string_lossy().to_string(),
        diagnostics_enabled,
        log_exists,
    })
}

/// `GET /updates` - check GitHub for a newer release (cached for an hour).
pub async fn updates(RawQuery(raw): RawQuery) -> Result<Json<UpdateCheckResponse>, crate::error::ApiError> {
    let params = Params::new(raw.as_deref());
    let force = params.bool("force", false)?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0);

    if !force {
        if let Some((cached, checked_at)) = cache().lock().unwrap().as_ref() {
            if now - checked_at < CACHE_TTL_SECONDS {
                return Ok(Json(cached.clone()));
            }
        }
    }

    let current = config::APP_VERSION.to_string();
    let mut result = UpdateCheckResponse {
        current_version: current.clone(),
        latest_version: None,
        update_available: false,
        release_url: None,
        release_name: None,
        download_url: None,
    };

    if let Some(client) = github_client() {
        if let Some(data) = fetch_json(&client, RELEASES_URL).await {
            if let Some(release) = data.as_array().and_then(|items| items.first()) {
                result = release_response(release, &current);
            } else if let Some(tags) = fetch_json(&client, TAGS_URL).await {
                if let Some(tag) = tags.as_array().and_then(|items| items.first()) {
                    let latest_tag = tag
                        .get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    let clean = latest_tag.trim_start_matches('v');
                    result = UpdateCheckResponse {
                        current_version: current.clone(),
                        latest_version: Some(latest_tag.clone()),
                        update_available: !clean.is_empty() && clean != current,
                        release_url: Some(format!(
                            "https://github.com/sunilsankar/DivYield/releases/tag/{latest_tag}"
                        )),
                        release_name: Some(latest_tag.clone()),
                        download_url: Some(format!(
                            "https://github.com/sunilsankar/DivYield/releases/download/{latest_tag}/{}",
                            fallback_file()
                        )),
                    };
                }
            }
        }
    }

    *cache().lock().unwrap() = Some((result.clone(), now));
    Ok(Json(result))
}

fn github_client() -> Option<reqwest::Client> {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(4))
        .user_agent("DivYield-App")
        .default_headers(
            reqwest::header::HeaderMap::from_iter([(
                reqwest::header::ACCEPT,
                "application/vnd.github.v3+json".parse().unwrap(),
            )]),
        )
        .build()
        .ok()
}

async fn fetch_json(client: &reqwest::Client, url: &str) -> Option<serde_json::Value> {
    let response = client.get(url).send().await.ok()?;
    if response.status() != reqwest::StatusCode::OK {
        return None;
    }
    response.json::<serde_json::Value>().await.ok()
}

fn release_response(release: &serde_json::Value, current: &str) -> UpdateCheckResponse {
    let latest_tag = release
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let clean = latest_tag.trim_start_matches('v');

    let mut download_url = String::new();
    if let Some(assets) = release.get("assets").and_then(|v| v.as_array()) {
        for asset in assets {
            let name = asset.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let matches = if cfg!(target_os = "windows") {
                name.ends_with(".msi") || name.ends_with(".zip")
            } else if cfg!(target_os = "macos") {
                name.ends_with(".dmg")
            } else {
                false
            };
            if matches {
                download_url = asset
                    .get("browser_download_url")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                break;
            }
        }
    }

    if download_url.is_empty() && !latest_tag.is_empty() {
        download_url = format!(
            "https://github.com/sunilsankar/DivYield/releases/download/{latest_tag}/{}",
            fallback_file()
        );
    }

    let html_url = release
        .get("html_url")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    UpdateCheckResponse {
        current_version: current.to_string(),
        latest_version: Some(latest_tag.clone()),
        update_available: !clean.is_empty() && clean != current,
        release_url: Some(if html_url.is_empty() {
            format!("https://github.com/sunilsankar/DivYield/releases/tag/{latest_tag}")
        } else {
            html_url
        }),
        release_name: Some(
            release
                .get("name")
                .and_then(|v| v.as_str())
                .filter(|name| !name.is_empty())
                .unwrap_or(&latest_tag)
                .to_string(),
        ),
        download_url: Some(download_url),
    }
}

fn fallback_file() -> &'static str {
    if cfg!(target_os = "windows") {
        "DivYield-Windows.msi"
    } else {
        "DivYield-macOS-universal.dmg"
    }
}
