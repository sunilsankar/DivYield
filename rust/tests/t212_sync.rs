//! Trading 212 sync against a mock server (port of the Python sync tests).

use axum::response::IntoResponse;
use axum::http::Uri;
use axum::Json;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use tokio::net::TcpListener;

/// Canned Trading 212 responses. The cash endpoint answers 429 once to
/// exercise the retry path, and the orders endpoint paginates. `summary_ok`
/// fakes a broken /equity/account/summary to exercise the currency fallbacks.
fn mock_app(cash_calls: Arc<AtomicUsize>, summary_ok: bool) -> axum::Router {
    axum::Router::new().fallback(move |uri: Uri| {
        let cash_calls = cash_calls.clone();
        async move {
            let path = uri.path();
            let cursor = uri
                .query()
                .and_then(|query| query.split("cursor=").nth(1))
                .map(|value| value.split('&').next().unwrap_or("").to_string());
            let body: Value = match path {
                "/api/v0/equity/account/cash" => {
                    if cash_calls.fetch_add(1, Ordering::SeqCst) == 0 {
                        return (
                            axum::http::StatusCode::TOO_MANY_REQUESTS,
                            [("Retry-After", "0.01")],
                            "rate limited",
                        )
                            .into_response();
                    }
                    json!({"free": 1000.0, "total": 2500.0, "ppl": 120.0})
                }
                "/api/v0/equity/account/summary" => {
                    if !summary_ok {
                        return (axum::http::StatusCode::NOT_FOUND, "not found").into_response();
                    }
                    json!({"currency": "EUR", "ppl": 120.0})
                }
                "/api/v0/equity/metadata/instruments" => json!([
                    {"ticker": "ASML_NL_EQ", "name": "ASML Holding", "currencyCode": "EUR", "isin": "NL0010273215"}
                ]),
                "/api/v0/equity/portfolio" => json!([
                    {"ticker": "ASML_NL_EQ", "quantity": 2.0, "averagePrice": 500.0, "currentPrice": 600.0, "ppl": 200.0, "fxPpl": 0.0}
                ]),
                "/api/v0/equity/history/orders" => {
                    if cursor.is_none() {
                        json!({
                            "items": [{
                                "order": {"id": 1, "ticker": "ASML_NL_EQ", "side": "BUY", "status": "FILLED"},
                                "fill": {"id": 9, "quantity": 2.0, "price": 500.0, "filledAt": "2026-01-05T10:00:00Z"}
                            }],
                            "nextPagePath": "/api/v0/equity/history/orders?cursor=page2token"
                        })
                    } else {
                        json!({
                            "items": [{
                                "order": {"id": 2, "ticker": "ASML_NL_EQ", "side": "SELL", "status": "FILLED"},
                                "fill": {"id": 10, "quantity": -1.0, "price": 600.0, "filledAt": "2026-02-05T10:00:00Z"}
                            }],
                            "nextPagePath": null
                        })
                    }
                }
                "/api/v0/equity/history/transactions" => json!({
                    "items": [{"id": "tx1", "type": "INTEREST", "amount": 5.5, "currency": "EUR", "dateTime": "2026-02-01T00:00:00Z"}],
                    "nextPagePath": null
                }),
                "/api/v0/equity/history/dividends" => json!({
                    "items": [{"id": "d1", "ticker": "ASML_NL_EQ", "amount": 10.5, "currency": "EUR", "paidOn": "2026-03-01T00:00:00Z"}],
                    "nextPagePath": null
                }),
                _ => json!({}),
            };
            Json(body).into_response()
        }
    })
}

#[tokio::test]
async fn syncs_holdings_transactions_and_dividends() {
    let dir = tempfile::tempdir().unwrap();

    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let cash_calls = Arc::new(AtomicUsize::new(0));
    let app = mock_app(cash_calls.clone(), true);
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    std::env::set_var("DIVYIELD_DATA_DIR", dir.path());
    std::env::set_var("DIVYIELD_NO_KEYRING", "1");
    std::env::set_var("DIVYIELD_T212_BASE_URL", format!("http://{addr}"));
    divyield::secrets::save_trading212_credentials("test-key", Some("test-secret"), "live");

    let pool = divyield::db::pool(&dir.path().join("divyield.db")).unwrap();
    {
        let conn = pool.get().unwrap();
        conn.execute(
            "INSERT INTO holdings (provider, external_id, ticker, name, currency, quantity, average_price, current_price, market_value, updated_at)
             VALUES ('trading212', 'OLD_NL_EQ', 'OLD', 'Old position', 'EUR', 1.0, 10.0, 10.0, 10.0, '2026-01-01T00:00:00+00:00')",
            [],
        )
        .unwrap();
    }
    let mut progress = |_step: usize, _total: usize, _msg: &str| {};
    let outcome = divyield::services::t212_sync::sync_trading212(&pool, &mut progress).await;

    assert!(outcome.success, "sync failed: {:?}", outcome.error);
    assert_eq!(outcome.holdings_count, 1);
    assert_eq!(outcome.orders_count, 2, "both order pages are fetched");
    assert_eq!(outcome.transactions_count, 1);
    assert_eq!(outcome.dividends_count, 1);
    assert_eq!(outcome.account_currency, "EUR");
    assert_eq!(outcome.free_cash, 1000.0);
    assert_eq!(outcome.total_cash, 2500.0);
    assert_eq!(
        cash_calls.load(Ordering::SeqCst),
        2,
        "the 429 answer is retried"
    );

    let conn = pool.get().unwrap();

    // Holdings: ticker trimmed at the "_", market value = qty * price * fx.
    let holding: (String, String, f64, f64, f64, String) = conn
        .query_row(
            "SELECT ticker, name, quantity, current_price, market_value, currency FROM holdings WHERE external_id = 'ASML_NL_EQ'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
        )
        .unwrap();
    assert_eq!(holding.0, "ASML");
    assert_eq!(holding.1, "ASML Holding");
    assert_eq!(holding.2, 2.0);
    assert_eq!(holding.3, 600.0);
    assert_eq!(holding.4, 1200.0);
    assert_eq!(holding.5, "EUR");

    // Order: keyed by fill id.
    let order: (String, String, f64, f64) = conn
        .query_row(
            "SELECT ticker, type, quantity, amount FROM transactions WHERE external_id = 't212-fill-9'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .unwrap();
    assert_eq!(order.0, "ASML");
    assert_eq!(order.1, "BUY");
    assert_eq!(order.2, 2.0);
    assert_eq!(order.3, 1000.0);

    // Second page: the sell fill.
    let sell: (String, String, f64, f64) = conn
        .query_row(
            "SELECT ticker, type, quantity, amount FROM transactions WHERE external_id = 't212-fill-10'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .unwrap();
    assert_eq!(sell.1, "SELL");
    assert_eq!(sell.2, 1.0);
    assert_eq!(sell.3, 600.0);

    // Cash transaction with interest in the type.
    let cash: (String, String, f64) = conn
        .query_row(
            "SELECT type, currency, amount FROM transactions WHERE external_id = 't212-tx-tx1'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(cash.0, "INTEREST");
    assert_eq!(cash.1, "EUR");
    assert_eq!(cash.2, 5.5);

    // Dividend: date truncated to the day, status RECEIVED.
    let div: (String, String, f64, String, String) = conn
        .query_row(
            "SELECT ticker, payment_date, amount, status, source FROM dividend_events WHERE external_id = 't212-div-d1'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .unwrap();
    assert_eq!(div.0, "ASML");
    assert_eq!(div.1, "2026-03-01");
    assert_eq!(div.2, 10.5);
    assert_eq!(div.3, "RECEIVED");
    assert_eq!(div.4, "TRADING212");

    // Settings written by the sync.
    assert_eq!(divyield::db::setting(&conn, "account_currency", ""), "EUR");
    assert_eq!(
        divyield::db::setting(&conn, "account_currency_source", ""),
        "trading212"
    );
    assert_eq!(
        divyield::db::setting(&conn, "account_free_cash", ""),
        "1000.0"
    );
    assert_eq!(
        divyield::db::setting(&conn, "trading212_sync_status", ""),
        "connected"
    );
    assert!(!divyield::db::setting(&conn, "trading212_last_synced", "").is_empty());

    // Positions that left the portfolio are dropped.
    let stale: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM holdings WHERE external_id = 'OLD_NL_EQ'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(stale, 0);
    let remaining: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM holdings WHERE provider = 'trading212'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(remaining, 1);
}

// A second test would race on the process-wide DIVYIELD_DATA_DIR, so the
// stale-position case lives in the same test as the happy path.
