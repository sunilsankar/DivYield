//! Contract test: the Rust API must keep the published /api/v1 contract.

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use http_body_util::BodyExt;
use rusqlite::Connection;
use tower::ServiceExt;

async fn request(
    app: axum::Router,
    method: Method,
    uri: &str,
) -> (StatusCode, String) {
    let res = app
        .oneshot(Request::builder().method(method).uri(uri).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = res.status();
    let body = res.into_body().collect().await.unwrap().to_bytes();
    (status, String::from_utf8_lossy(&body).to_string())
}

async fn get_json(app: axum::Router, uri: &str) -> serde_json::Value {
    let (status, body) = request(app, Method::GET, uri).await;
    assert_eq!(status, StatusCode::OK, "{uri} -> {body}");
    serde_json::from_str(&body).unwrap_or(serde_json::Value::Null)
}

async fn post_json(app: axum::Router, uri: &str, body: &str) -> (StatusCode, String) {
    let res = app
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(uri)
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = res.status();
    let text = res.into_body().collect().await.unwrap().to_bytes();
    (status, String::from_utf8_lossy(&text).to_string())
}

fn contract_db(path: &std::path::Path) {
    let conn = Connection::open(path).unwrap();
    divyield::db::init(&conn).unwrap();
    conn.execute_batch(
        "INSERT INTO holdings
           (provider, external_id, ticker, name, quantity, average_price, current_price,
            market_value, currency, sector, annual_dividend, dividend_yield, payout_frequency)
         VALUES
           ('T212', 'h1', 'ASML_NL_EQ', 'ASML Holding', 10.0, 700.0, 850.0, 8500.0, 'EUR', 'Technology', 60.0, 1.5, 'Quarterly'),
           ('T212', 'h2', 'NN_NL_EQ', 'NN Group', 100.0, 35.0, 42.0, 4200.0, 'EUR', 'Financials', 320.0, 7.6, 'Semi-Annual');
         INSERT INTO transactions
           (source, external_id, ticker, type, quantity, price, amount, currency, date, notes)
         VALUES
           ('T212', 't1', 'ASML_NL_EQ', 'BUY', 10.0, 700.0, 7000.0, 'EUR', '2025-01-10T10:00:00Z', 'Initial purchase'),
           ('T212', 't2', 'NN_NL_EQ', 'BUY', 100.0, 35.0, 3500.0, 'EUR', '2025-01-15T11:00:00Z', 'Dividend capture');
         INSERT INTO dividend_events
           (ticker, amount, currency, payment_date, ex_dividend_date, source, status, external_id)
         VALUES
           ('NN_NL_EQ', 160.0, 'EUR', '2025-06-20', '2025-06-10', 'TRADING212', 'RECEIVED', 'div1'),
           ('ASML_NL_EQ', 30.0, 'EUR', '2026-11-15', '2026-11-01', 'EODHD', 'EXPECTED', 'div2');",
    )
    .unwrap();
    divyield::db::set_setting(&conn, "account_currency", "EUR").unwrap();
    divyield::db::set_setting(&conn, "account_free_cash", "1500.0").unwrap();
}

#[tokio::test]
async fn calendar_returns_received_and_expected_events() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("contract.db");
    contract_db(&db_path);

    let app = divyield::build_router(&db_path).unwrap();
    let data = get_json(app, "/api/v1/calendar").await;
    assert!(data.get("events").is_some());
    assert_eq!(data["total_received"], 160.0);
    assert_eq!(data["total_expected"], 30.0);
    assert_eq!(data["total_amount"], 190.0);
    assert_eq!(data["count"], 2);

    let app = divyield::build_router(&db_path).unwrap();
    let data = get_json(app, "/api/v1/calendar?status=RECEIVED").await;
    assert_eq!(data["count"], 1);
    assert_eq!(data["events"][0]["status"], "RECEIVED");

    let app = divyield::build_router(&db_path).unwrap();
    let data = get_json(app, "/api/v1/calendar?ticker=ASML").await;
    assert_eq!(data["count"], 1);
    assert_eq!(data["events"][0]["ticker"], "ASML_NL_EQ");
}

#[tokio::test]
async fn analytics_endpoints_report_the_same_totals() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("contract.db");
    contract_db(&db_path);

    let app = divyield::build_router(&db_path).unwrap();
    let allocation = get_json(app, "/api/v1/analytics/allocation").await;
    assert_eq!(allocation["total_value"], 12700.0);
    assert_eq!(allocation["sectors"].as_array().unwrap().len(), 2);
    assert_eq!(allocation["top_holdings"].as_array().unwrap().len(), 2);

    let app = divyield::build_router(&db_path).unwrap();
    let dividends = get_json(app, "/api/v1/analytics/dividends").await;
    assert_eq!(dividends["annual_dividend_income"], 380.0);
    assert!(dividends["current_portfolio_yield"].as_f64().unwrap() > 0.0);
    assert!(dividends["yield_on_cost"].as_f64().unwrap() > 0.0);

    let app = divyield::build_router(&db_path).unwrap();
    let value = get_json(app, "/api/v1/analytics/value").await;
    assert_eq!(value["holdings_value"], 12700.0);
    assert_eq!(value["uninvested_cash"], 1500.0);
    assert_eq!(value["total_portfolio_value"], 14200.0);
    assert_eq!(value["holdings_count"], 2);
}

#[tokio::test]
async fn tax_summary_and_report_keep_their_fields() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("contract.db");
    contract_db(&db_path);

    let app = divyield::build_router(&db_path).unwrap();
    let summary = get_json(app, "/api/v1/tax/summary?year=2025").await;
    assert_eq!(summary["jurisdiction"], "Netherlands");
    assert_eq!(summary["tax_year"], 2025);
    assert!(summary.get("taxable_assets").is_some());
    assert!(summary.get("estimated_net_liability").is_some());

    let app = divyield::build_router(&db_path).unwrap();
    let report = get_json(app, "/api/v1/tax/report?year=2025").await;
    assert!(report.get("assumptions").is_some());
    assert!(report.get("total_assets").is_some());
}

#[tokio::test]
async fn export_endpoints_return_csv() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("contract.db");
    contract_db(&db_path);

    for (uri, needle) in [
        ("/api/v1/export/transactions", "ASML_NL_EQ"),
        ("/api/v1/export/dividends", "NN_NL_EQ"),
        ("/api/v1/export/yahoo", "Symbol,Current Price"),
    ] {
        let app = divyield::build_router(&db_path).unwrap();
        let (status, body) = request(app, Method::GET, uri).await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.contains(needle), "{uri} missing {needle}");
    }
}

/// The candidate discovery of the Android app: the routes exist and the
/// validation needs a ticker.
#[tokio::test]
async fn instrument_routes_validate_their_input() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("contract.db");
    contract_db(&db_path);

    let app = divyield::build_router(&db_path).unwrap();
    let (status, body) = post_json(app, "/api/v1/instruments/validate", "{}").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert!(body.contains("ticker"), "{body} missing the ticker error");

    let app = divyield::build_router(&db_path).unwrap();
    let (status, _) = post_json(
        app,
        "/api/v1/instruments/validate",
        r#"{"ticker":""}"#,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

/// Security audit: the API must stay read-only, there are no trading routes.
#[tokio::test]
async fn no_trading_order_execution_routes_exist() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("contract.db");
    contract_db(&db_path);

    let forbidden = [
        "/api/v1/orders",
        "/api/v1/orders/execute",
        "/api/v1/order/place",
        "/api/v1/trade/buy",
        "/api/v1/trade/sell",
        "/api/v1/portfolio/buy",
        "/api/v1/portfolio/sell",
        "/api/v1/transfer",
    ];

    for route in forbidden {
        for method in [Method::GET, Method::POST, Method::PUT, Method::DELETE] {
            let app = divyield::build_router(&db_path).unwrap();
            let (status, _) = request(app, method.clone(), route).await;
            assert!(
                status == StatusCode::NOT_FOUND || status == StatusCode::METHOD_NOT_ALLOWED,
                "{method} {route} returned {status}"
            );
        }
    }
}
