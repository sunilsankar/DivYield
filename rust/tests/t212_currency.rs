//! Account currency fallbacks during a Trading 212 sync
//! (port of backend/tests/test_account_currency.py).
//!
//! Both scenarios live in one test: the data dir is a process-wide env var,
//! so parallel tests would race.

use axum::http::Uri;
use axum::response::IntoResponse;
use axum::Json;
use serde_json::{json, Value};
use tokio::net::TcpListener;

/// /equity/account/summary fails (404) and /equity/account/cash carries no
/// currency, like the real API.
fn mock_app() -> axum::Router {
    axum::Router::new().fallback(|uri: Uri| async move {
        let body: Value = match uri.path() {
            "/api/v0/equity/account/cash" => json!({"free": 10.0, "total": 110.0, "ppl": 5.0}),
            "/api/v0/equity/account/summary" => {
                return (axum::http::StatusCode::NOT_FOUND, "not found").into_response();
            }
            "/api/v0/equity/metadata/instruments" => json!([
                {"ticker": "VUSAl_EQ", "name": "Vanguard S&P 500", "currencyCode": "GBX"}
            ]),
            "/api/v0/equity/portfolio" => json!([
                {"ticker": "VUSAl_EQ", "quantity": 1.0, "averagePrice": 9000.0,
                 "currentPrice": 10000.0, "ppl": 10.0, "fxPpl": 0.0}
            ]),
            "/api/v0/equity/history/orders" => json!({"items": [], "nextPagePath": null}),
            "/api/v0/equity/history/transactions" => json!({"items": [], "nextPagePath": null}),
            "/api/v0/equity/history/dividends" => json!({"items": [], "nextPagePath": null}),
            _ => json!({}),
        };
        Json(body).into_response()
    })
}

/// Start the mock server and point the client at it.
async fn start_mock() -> String {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, mock_app()).await.unwrap();
    });
    format!("http://{addr}")
}

#[tokio::test]
async fn currency_falls_back_to_preference_then_to_eur() {
    // 1. Without a summary and without a currency in the cash payload, the
    //    base currency preference wins.
    let dir = tempfile::tempdir().unwrap();
    let base_url = start_mock().await;

    std::env::set_var("DIVYIELD_DATA_DIR", dir.path());
    std::env::set_var("DIVYIELD_NO_KEYRING", "1");
    std::env::set_var("DIVYIELD_T212_BASE_URL", base_url);
    divyield::secrets::save_trading212_credentials("test-key", Some("test-secret"), "live");

    let pool = divyield::db::pool(&dir.path().join("divyield.db")).unwrap();
    {
        let conn = pool.get().unwrap();
        divyield::db::set_setting(&conn, "base_currency", "GBP").unwrap();
    }
    let mut progress = |_step: usize, _total: usize, _msg: &str| {};
    let outcome = divyield::services::t212_sync::sync_trading212(&pool, &mut progress).await;

    assert!(outcome.success, "sync failed: {:?}", outcome.error);
    assert_eq!(outcome.account_currency, "GBP");
    {
        let conn = pool.get().unwrap();
        assert_eq!(divyield::db::setting(&conn, "account_currency", ""), "GBP");
        assert_eq!(
            divyield::db::setting(&conn, "account_currency_source", ""),
            "preference"
        );
    }

    // 2. Without a preference either, the sync falls back to EUR.
    let dir2 = tempfile::tempdir().unwrap();
    std::env::set_var("DIVYIELD_DATA_DIR", dir2.path());
    // The credentials live in the data dir, so they are written again.
    divyield::secrets::save_trading212_credentials("test-key", Some("test-secret"), "live");
    let pool2 = divyield::db::pool(&dir2.path().join("divyield.db")).unwrap();
    {
        let conn = pool2.get().unwrap();
        conn.execute("DELETE FROM settings WHERE key = 'base_currency';", [])
            .unwrap();
    }
    let mut progress = |_step: usize, _total: usize, _msg: &str| {};
    let outcome2 = divyield::services::t212_sync::sync_trading212(&pool2, &mut progress).await;

    assert!(outcome2.success, "sync failed: {:?}", outcome2.error);
    assert_eq!(outcome2.account_currency, "EUR");
    let conn = pool2.get().unwrap();
    assert_eq!(divyield::db::setting(&conn, "account_currency_source", ""), "default");
}
