pub mod config;
pub mod csv;
pub mod csv_data;
pub mod db;
pub mod error;
pub mod logger;
pub mod providers;
pub mod round;
pub mod routes;
pub mod secrets;
pub mod services;
pub mod static_assets;
pub mod yahoo;

use std::path::Path;
use std::sync::Arc;

use axum::http::{header, HeaderValue, Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use tokio::net::TcpListener;
use tower_http::cors::CorsLayer;

#[derive(Clone)]
pub struct AppState {
    pub db: db::DbPool,
    pub sync_state: Arc<services::combined_sync::SyncState>,
}

pub fn build_state(db_path: &Path) -> Result<AppState, Box<dyn std::error::Error>> {
    Ok(AppState {
        db: db::pool(db_path)?,
        sync_state: Arc::new(services::combined_sync::SyncState::new()),
    })
}

pub fn build_router(db_path: &Path) -> Result<Router, Box<dyn std::error::Error>> {
    Ok(router(build_state(db_path)?))
}

pub fn router(state: AppState) -> Router {
    let prefix = config::API_V1_PREFIX;
    Router::new()
        .route(
            &format!("{prefix}/health"),
            get(routes::health::health),
        )
        .route(
            &format!("{prefix}/updates"),
            get(routes::health::updates),
        )
        .route(&format!("{prefix}/portfolio"), get(routes::portfolio::portfolio))
        .route(&format!("{prefix}/holdings"), get(routes::portfolio::holdings))
        .route(
            &format!("{prefix}/holdings/closed"),
            get(routes::portfolio::closed_positions),
        )
        .route(
            &format!("{prefix}/transactions"),
            get(routes::transactions::transactions),
        )
        .route(
            &format!("{prefix}/dividends"),
            get(routes::dividends::received_dividends),
        )
        .route(
            &format!("{prefix}/dividends/expected"),
            get(routes::dividends::expected_dividends),
        )
        .route(
            &format!("{prefix}/calendar"),
            get(routes::dividends::calendar),
        )
        .route(
            &format!("{prefix}/preferences"),
            get(routes::preferences::get_preferences).post(routes::preferences::update_preferences),
        )
        .route(
            &format!("{prefix}/system/factory-reset"),
            axum::routing::post(routes::system::factory_reset),
        )
        .route(
            &format!("{prefix}/export/transactions"),
            get(routes::export::export_transactions),
        )
        .route(
            &format!("{prefix}/export/dividends"),
            get(routes::export::export_dividends),
        )
        .route(
            &format!("{prefix}/export/yahoo"),
            get(routes::export::export_yahoo),
        )
        .route(
            &format!("{prefix}/mappings"),
            get(routes::mappings::list_mappings).post(routes::mappings::create_mapping),
        )
        .route(
            &format!("{prefix}/mappings/{{mapping_id}}"),
            axum::routing::delete(routes::mappings::delete_mapping),
        )
        .route(
            &format!("{prefix}/data-tools/cash-interest"),
            get(routes::data_tools::list_cash_interest),
        )
        .route(
            &format!("{prefix}/data-tools/cash-interest/estimate"),
            axum::routing::post(routes::data_tools::estimate_cash_interest),
        )
        .route(
            &format!("{prefix}/data-tools/manual-holdings"),
            axum::routing::post(routes::data_tools::manual_holding),
        )
        .route(
            &format!("{prefix}/data-tools/manual-transactions"),
            axum::routing::post(routes::data_tools::manual_transaction),
        )
        .route(
            &format!("{prefix}/data-tools/export.csv"),
            get(routes::data_tools::export_csv),
        )
        .route(
            &format!("{prefix}/data-tools/import.csv"),
            axum::routing::post(routes::data_tools::import_csv),
        )
        .route(&format!("{prefix}/tax/rules"), get(routes::tax::rules))
        .route(
            &format!("{prefix}/tax/netherlands"),
            get(routes::tax::netherlands),
        )
        .route(
            &format!("{prefix}/tax/netherlands/export"),
            get(routes::tax::export),
        )
        .route(&format!("{prefix}/tax/summary"), get(routes::tax::summary))
        .route(&format!("{prefix}/tax/report"), get(routes::tax::report))
        .route(
            &format!("{prefix}/security/status"),
            get(routes::security::status),
        )
        .route(
            &format!("{prefix}/security/verify"),
            axum::routing::post(routes::security::verify),
        )
        .route(
            &format!("{prefix}/security/set"),
            axum::routing::post(routes::security::set),
        )
        .route(
            &format!("{prefix}/security/remove"),
            axum::routing::post(routes::security::remove),
        )
        .route(
            &format!("{prefix}/connections"),
            get(routes::credentials::connections),
        )
        .route(
            &format!("{prefix}/credentials/trading212"),
            axum::routing::post(routes::credentials::save_credentials)
                .delete(routes::credentials::delete_credentials),
        )
        .route(
            &format!("{prefix}/credentials/trading212/test"),
            axum::routing::post(routes::credentials::test_credentials),
        )
        .route(
            &format!("{prefix}/enrich"),
            axum::routing::post(routes::mappings::trigger_enrichment),
        )
        .route(&format!("{prefix}/sync"), axum::routing::post(routes::sync::run_sync))
        .route(&format!("{prefix}/sync/status"), get(routes::sync::status))
        .route(
            &format!("{prefix}/sync/settings"),
            get(routes::sync::get_settings).post(routes::sync::update_settings),
        )
        .route(
            &format!("{prefix}/analytics/overview"),
            get(routes::analytics::get_analytics_overview),
        )
        .route(
            &format!("{prefix}/analytics/allocation"),
            get(routes::analytics::get_analytics_allocation),
        )
        .route(
            &format!("{prefix}/analytics/dividends"),
            get(routes::analytics::get_analytics_dividends),
        )
        .route(
            &format!("{prefix}/analytics/value"),
            get(routes::analytics::get_analytics_value),
        )
        .route(
            &format!("{prefix}/analytics/projections"),
            get(routes::analytics::get_dividend_projections),
        )
        .route(
            &format!("{prefix}/analytics/growth"),
            get(routes::analytics::get_dividend_growth),
        )
        .route(
            &format!("{prefix}/analytics/diversification"),
            get(routes::analytics::get_analytics_diversification),
        )
        .route(
            &format!("{prefix}/analytics/income-planner"),
            get(routes::analytics::get_income_planner),
        )
        .fallback(fallback)
        .layer(cors_layer())
        .with_state(state)
}

/// CORS origins mirroring the Python backend's `CORS_ORIGINS`.
///
/// Credentials are allowed (like Starlette), so the methods and headers are
/// listed explicitly: tower-http rejects a wildcard header list with
/// `Access-Control-Allow-Credentials: true`.
fn cors_layer() -> CorsLayer {
    CorsLayer::new()
        .allow_origin(vec![
            HeaderValue::from_static("http://localhost:5173"),
            HeaderValue::from_static("http://127.0.0.1:5173"),
            HeaderValue::from_static("http://localhost:3000"),
            HeaderValue::from_static("http://127.0.0.1:3000"),
            HeaderValue::from_static("http://localhost:8000"),
            HeaderValue::from_static("http://127.0.0.1:8000"),
        ])
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([
            header::ACCEPT,
            header::AUTHORIZATION,
            header::CONTENT_TYPE,
            header::ORIGIN,
            header::HeaderName::from_static("x-requested-with"),
        ])
        .allow_credentials(true)
}

/// Binds the local API server; port 0 picks a free port.
pub async fn bind(port: u16) -> Result<(TcpListener, Router, AppState), Box<dyn std::error::Error>> {
    let state = build_state(&config::db_path())?;
    let router = router(state.clone());
    let listener = TcpListener::bind(("127.0.0.1", port)).await?;
    Ok((listener, router, state))
}

/// Serves the embedded React build; unknown paths fall back to index.html (SPA).
async fn fallback(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');

    if path.starts_with("api/") {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "detail": "API route not found" })),
        )
            .into_response();
    }

    if !path.is_empty() {
        if let Some(res) = static_assets::get(path) {
            return res;
        }
    }

    static_assets::get("index.html").unwrap_or_else(|| {
        (
            StatusCode::NOT_FOUND,
            "frontend build missing from binary",
        )
            .into_response()
    })
}
