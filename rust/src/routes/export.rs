use std::collections::VecDeque;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

use axum::body::Bytes;
use axum::extract::{Path as AxumPath, RawQuery, State};
use axum::http::{header, HeaderMap};
use axum::response::Response;
use axum::Json;
use serde_json::{json, Value};

use crate::error::ApiError;
use crate::routes::params::Params;

struct StagedExport {
    filename: String,
    content_type: String,
    bytes: Vec<u8>,
}

const MAX_STAGED_EXPORTS: usize = 16;

fn staged_store() -> &'static Mutex<VecDeque<(String, StagedExport)>> {
    static STORE: OnceLock<Mutex<VecDeque<(String, StagedExport)>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(VecDeque::new()))
}

fn safe_filename(raw: &str) -> String {
    let base = Path::new(raw)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("")
        .chars()
        .filter(|ch| !ch.is_control() && !matches!(ch, '"' | '\\' | '/'))
        .collect::<String>();
    if base.trim().is_empty() {
        "export.bin".to_string()
    } else {
        base
    }
}

fn safe_content_type(headers: &HeaderMap) -> String {
    let raw = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("application/octet-stream");
    match raw.split(';').next().map(str::trim).unwrap_or("") {
        "application/pdf" => "application/pdf".to_string(),
        "text/csv" => "text/csv; charset=utf-8".to_string(),
        _ => "application/octet-stream".to_string(),
    }
}

/// Stage a client-generated export (PDF/CSV) so the desktop webview can download
/// it via a normal HTTP attachment response instead of a blob: URL.
pub async fn stage_export(
    RawQuery(raw): RawQuery,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<Value>, ApiError> {
    if body.is_empty() {
        return Err(ApiError::http(400, "Export payload is empty."));
    }
    let params = Params::new(raw.as_deref());
    let filename = safe_filename(params.text("filename").unwrap_or("export.bin"));
    let content_type = safe_content_type(&headers);
    let id = format!("{:016x}", rand::random::<u64>());

    let mut store = staged_store()
        .lock()
        .map_err(|_| ApiError::Internal("staged export store poisoned".to_string()))?;
    while store.len() >= MAX_STAGED_EXPORTS {
        store.pop_front();
    }
    store.push_back((
        id.clone(),
        StagedExport {
            filename,
            content_type,
            bytes: body.to_vec(),
        },
    ));

    Ok(Json(json!({
        "id": id,
        "url": format!("{}/export/stage/{id}", crate::config::API_V1_PREFIX),
    })))
}

pub async fn download_staged(AxumPath(id): AxumPath<String>) -> Result<Response, ApiError> {
    let entry = {
        let mut store = staged_store()
            .lock()
            .map_err(|_| ApiError::Internal("staged export store poisoned".to_string()))?;
        store
            .iter()
            .position(|(key, _)| key == &id)
            .and_then(|idx| store.remove(idx))
            .map(|(_, item)| item)
    }
    .ok_or_else(|| ApiError::http(404, "Export not found or already downloaded."))?;

    Ok(Response::builder()
        .header(header::CONTENT_TYPE, entry.content_type)
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{}\"", entry.filename),
        )
        .header(header::CACHE_CONTROL, "no-store")
        .body(axum::body::Body::from(entry.bytes))
        .expect("valid response"))
}

fn csv_response(body: String, filename: &str) -> Response {
    Response::builder()
        .header(header::CONTENT_TYPE, "text/csv")
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{filename}\""),
        )
        .body(axum::body::Body::from(body))
        .expect("valid response")
}

pub async fn export_transactions(
    State(state): State<crate::AppState>,
) -> Result<Response, ApiError> {
    let conn = state.db.get()?;
    let body = crate::csv_data::transactions_csv(&conn)?;
    Ok(csv_response(
        body,
        &format!("divyield_transactions_{}.csv", today()),
    ))
}

pub async fn export_dividends(State(state): State<crate::AppState>) -> Result<Response, ApiError> {
    let conn = state.db.get()?;
    let body = crate::csv_data::dividends_csv(&conn)?;
    Ok(csv_response(body, &format!("divyield_dividends_{}.csv", today())))
}

pub async fn export_yahoo(State(state): State<crate::AppState>) -> Result<Response, ApiError> {
    let conn = state.db.get()?;
    let body = crate::csv_data::yahoo_portfolio_csv(&conn, &today())?;
    Ok(csv_response(
        body,
        &format!("divyield_yahoo_portfolio_{}.csv", today()),
    ))
}

fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}
