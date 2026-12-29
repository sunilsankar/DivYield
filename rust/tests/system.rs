use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use rusqlite::Connection;
use std::sync::Mutex;
use tower::ServiceExt;

static ENV_LOCK: Mutex<()> = Mutex::new(());

async fn get(app: axum::Router, uri: &str) -> (StatusCode, serde_json::Value) {
    let res = app
        .oneshot(Request::builder().method("GET").uri(uri).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = res.status();
    let body = res.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&body).unwrap())
}

async fn post(app: axum::Router, uri: &str, payload: serde_json::Value) -> (StatusCode, serde_json::Value) {
    let res = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(uri)
                .header("content-type", "application/json")
                .body(Body::from(payload.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = res.status();
    let body = res.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&body).unwrap())
}

#[tokio::test]
async fn factory_reset_wipes_records_and_credentials() {
    let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().unwrap();
    std::env::set_var("DIVYIELD_DATA_DIR", dir.path());

    let db_path = dir.path().join("divyield.db");
    let conn = Connection::open(&db_path).unwrap();
    divyield::db::init(&conn).unwrap();
    conn.execute_batch(
        "INSERT INTO holdings (provider, external_id, ticker, name, quantity, average_price,
                               current_price, market_value, currency)
         VALUES ('MANUAL', 'x1', 'AAA', 'AAA Inc', 10, 10, 12, 120, 'EUR');
         INSERT INTO transactions (date, ticker, type, quantity, price, amount, currency,
                                  external_id, source)
         VALUES ('2024-05-01', 'AAA', 'BUY', 10, 10, -100, 'EUR', 't1', 'MANUAL');",
    )
    .unwrap();
    drop(conn);

    divyield::secrets::save_trading212_credentials("api-key", Some("api-secret"), "live");
    assert!(divyield::secrets::get_trading212_credentials().is_some());

    let app = divyield::build_router(&db_path).unwrap();
    let (status, json) = post(
        app,
        "/api/v1/system/factory-reset",
        serde_json::json!({ "clear_credentials": true }),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["success"], true);
    assert_eq!(
        json["message"],
        "All database records and API credentials have been completely wiped."
    );
    assert_eq!(json["details"]["credentials_cleared"], true);

    let conn = Connection::open(&db_path).unwrap();
    let holdings: i64 = conn
        .query_row("SELECT COUNT(*) FROM holdings;", [], |row| row.get(0))
        .unwrap();
    let transactions: i64 = conn
        .query_row("SELECT COUNT(*) FROM transactions;", [], |row| row.get(0))
        .unwrap();
    assert_eq!(holdings, 0);
    assert_eq!(transactions, 0);

    let base_currency: String = conn
        .query_row(
            "SELECT value FROM settings WHERE key = 'base_currency';",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(base_currency, "EUR");

    assert!(divyield::secrets::get_trading212_credentials().is_none());
}

#[tokio::test]
async fn diagnostics_toggle_creates_and_disables_log_path() {
    let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().unwrap();
    std::env::set_var("DIVYIELD_DATA_DIR", dir.path());

    let db_path = dir.path().join("divyield.db");
    let expected_log = dir.path().join("divyield.log");

    // Disabled by default: toggling shouldn't have created divyield.log yet.
    let app = divyield::build_router(&db_path).unwrap();
    let (status, prefs) = get(app, "/api/v1/preferences").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(prefs["diagnostics_enabled"], false);
    assert_eq!(prefs["log_exists"], false);
    assert!(!expected_log.exists());

    divyield::log_info!("ignored while disabled");
    assert!(!expected_log.exists());

    // Enabling immediately creates the log path and starts recording.
    let app = divyield::build_router(&db_path).unwrap();
    let (status, updated) = post(
        app,
        "/api/v1/preferences",
        serde_json::json!({ "diagnostics_enabled": true }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["diagnostics_enabled"], true);
    assert_eq!(updated["log_exists"], true);
    assert!(expected_log.is_file());

    divyield::log_info!("probe diagnostic line");
    let contents = std::fs::read_to_string(&expected_log).unwrap();
    assert!(contents.contains("Diagnostic logging enabled"));
    assert!(contents.contains("probe diagnostic line"));

    // Disabling persists and stops writing further log lines.
    let app = divyield::build_router(&db_path).unwrap();
    let (status, disabled) = post(
        app,
        "/api/v1/preferences",
        serde_json::json!({ "diagnostics_enabled": false }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(disabled["diagnostics_enabled"], false);
    assert_eq!(disabled["base_currency"], "EUR");

    divyield::log_info!("must not be written");
    let contents_after = std::fs::read_to_string(&expected_log).unwrap();
    assert!(!contents_after.contains("must not be written"));
}
