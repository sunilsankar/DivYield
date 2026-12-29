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
    pub discovery_state: Arc<services::future_investments::DiscoveryState>,
}

pub fn build_state(db_path: &Path) -> Result<AppState, Box<dyn std::error::Error>> {
    let pool = db::pool(db_path)?;
    if let Ok(conn) = pool.get() {
        let diag_enabled =
            db::setting_opt(&conn, "diagnostics_enabled").as_deref() == Some("true");
        let _ = logger::set_enabled(diag_enabled);
    }
    Ok(AppState {
        db: pool,
        sync_state: Arc::new(services::combined_sync::SyncState::new()),
        discovery_state: Arc::new(services::future_investments::DiscoveryState::new()),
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
            &format!("{prefix}/export/stage"),
            axum::routing::post(routes::export::stage_export)
                .layer(axum::extract::DefaultBodyLimit::max(16 * 1024 * 1024)),
        )
        .route(
            &format!("{prefix}/export/stage/{{id}}"),
            get(routes::export::download_staged),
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
        .route(
            &format!("{prefix}/reports/periods"),
            get(routes::reporting::periods),
        )
        .route(
            &format!("{prefix}/reports/{{year}}"),
            get(routes::reporting::report_year),
        )
        .route(
            &format!("{prefix}/reports/{{year}}/{{month}}"),
            get(routes::reporting::report_month),
        )
        .route(
            &format!("{prefix}/instruments/candidates"),
            get(routes::instruments::candidates),
        )
        .route(
            &format!("{prefix}/instruments/discover"),
            axum::routing::post(routes::instruments::discover),
        )
        .route(
            &format!("{prefix}/instruments/discover/status"),
            get(routes::instruments::discover_status),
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

/// The Android webview loads the app from this fixed port; the URL lives in
/// `rust/tauri.android.conf.json`.
pub const ANDROID_PORT: u16 = 1430;

/// Binds the API server and serves it on the runtime; returns the bound port.
fn start_server(
    rt: &tokio::runtime::Runtime,
    port: u16,
) -> Result<(u16, AppState), Box<dyn std::error::Error>> {
    let (listener, router, state) = rt.block_on(bind(port))?;
    let bound_port = listener.local_addr()?.port();
    log_info!("DivYield API listening on http://127.0.0.1:{bound_port}");
    let scheduler_state = state.clone();
    rt.spawn(async move {
        services::scheduler::spawn_scheduler(scheduler_state);
        if let Err(err) = axum::serve(listener, router).await {
            log_error!("server error: {err}");
        }
    });
    Ok((bound_port, state))
}

/// Serves the API without a window (headless mode for CI and the parity harness).
pub fn serve_only(port: u16) -> Result<(), Box<dyn std::error::Error>> {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    start_server(&rt, port)?;
    rt.block_on(async { std::future::pending::<()>().await });
    Ok(())
}
/// Starts the API server and the Tauri window.
///
/// On the desktop the window is created here, pointing at the port the server
/// actually bound to. On Android the window comes from the config
/// (`tauri.android.conf.json`) and `desktop_window` is false.
pub fn run_app(
    port: u16,
    desktop_window: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let (bound_port, state) = start_server(&rt, port)?;

    // The phone syncs once at launch when the data is stale; the desktop keeps
    // its manual/daily schedule.
    maybe_launch_sync(&rt, state);

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(move |app| {
            if desktop_window {
                use tauri::Manager;
                use tauri_plugin_opener::OpenerExt;

                let url = tauri::Url::parse(&format!("http://127.0.0.1:{bound_port}"))?;
                let builder = tauri::WebviewWindowBuilder::new(
                    app.handle(),
                    "main",
                    tauri::WebviewUrl::External(url),
                )
                .title("DivYield")
                .inner_size(1280.0, 800.0)
                .min_inner_size(900.0, 600.0);
                // maximized() is desktop-only; it does not exist on Android.
                #[cfg(desktop)]
                let builder = {
                    let app_handle = app.handle().clone();
                    builder
                        .maximized(true)
                        .on_download(|_webview, event| match event {
                            tauri::webview::DownloadEvent::Requested { destination, .. } => {
                                #[cfg(target_os = "macos")]
                                {
                                    let Some(chosen) = prompt_save_path(destination) else {
                                        crate::log_info!("Download cancelled by user");
                                        return false;
                                    };
                                    // WKDownload fails if the target path already exists, even after Save As replace confirmation.
                                    if chosen.is_file() {
                                        let _ = std::fs::remove_file(&chosen);
                                    }
                                    *destination = chosen;
                                }
                                crate::log_info!("Saving download to {}", destination.display());
                                true
                            }
                            tauri::webview::DownloadEvent::Finished {
                                url,
                                path,
                                success: false,
                            } => {
                                crate::log_error!(
                                    "Download failed for {url} (path: {})",
                                    path.as_deref()
                                        .map(|p| p.display().to_string())
                                        .unwrap_or_else(|| "<none>".to_string())
                                );
                                true
                            }
                            _ => true,
                        })
                        .on_new_window(move |target_url, _features| {
                            if matches!(target_url.scheme(), "http" | "https") {
                                if target_url.host_str() == Some("127.0.0.1") {
                                    if let Some(window) = app_handle.get_webview_window("main") {
                                        let _ = window.navigate(target_url);
                                    }
                                } else {
                                    let _ = app_handle.opener().open_url(target_url.as_str(), None::<&str>);
                                }
                            }
                            tauri::webview::NewWindowResponse::Deny
                        })
                };
                builder.build()?;
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .map_err(|err| -> Box<dyn std::error::Error> { Box::new(err) })
}

/// Mobile entry point: on Android the Rust library is loaded by the Kotlin
/// activity, so `main()` never runs there.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    if let Err(err) = run_app(ANDROID_PORT, false) {
        log_error!("failed to start DivYield: {err}");
    }
}

/// Syncs once when the app starts, if credentials exist and the data is stale.
#[cfg(target_os = "android")]
async fn launch_sync(state: AppState) {
    let Ok(conn) = state.db.get() else {
        return;
    };
    let last_synced = db::setting_opt(&conn, "last_synced");
    drop(conn);
    if secrets::get_trading212_credentials().is_none() {
        return;
    }
    if services::combined_sync::sync_is_stale(last_synced.as_deref(), chrono::Duration::hours(24)) {
        log_info!("launch sync started");
        services::combined_sync::spawn_sync(&state.db, &state.sync_state, "AUTO");
    }
}

#[cfg(target_os = "android")]
fn maybe_launch_sync(rt: &tokio::runtime::Runtime, state: AppState) {
    rt.spawn(launch_sync(state));
}

#[cfg(all(desktop, target_os = "macos"))]
fn prompt_save_path(default_destination: &std::path::Path) -> Option<std::path::PathBuf> {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSModalResponseOK, NSSavePanel};
    use objc2_foundation::{NSString, NSURL};

    let mtm = MainThreadMarker::new()?;
    let panel = NSSavePanel::savePanel(mtm);
    panel.setCanCreateDirectories(true);
    if let Some(parent) = default_destination.parent() {
        let dir_str = NSString::from_str(&parent.to_string_lossy());
        let dir_url = NSURL::fileURLWithPath_isDirectory(&dir_str, true);
        panel.setDirectoryURL(Some(&dir_url));
    }
    if let Some(name) = default_destination.file_name().and_then(|n| n.to_str()) {
        let name_str = NSString::from_str(name);
        panel.setNameFieldStringValue(&name_str);
    }
    if panel.runModal() != NSModalResponseOK {
        return None;
    }
    let path = panel.URL()?.path()?;
    Some(std::path::PathBuf::from(path.to_string()))
}

#[cfg(not(target_os = "android"))]
fn maybe_launch_sync(_rt: &tokio::runtime::Runtime, _state: AppState) {}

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
