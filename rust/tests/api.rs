use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use rusqlite::Connection;
use tower::ServiceExt;

async fn get(app: axum::Router, uri: &str) -> (StatusCode, serde_json::Value) {
    let res = app
        .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = res.status();
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let json = serde_json::from_slice(&body).unwrap();
    (status, json)
}

fn seeded_db(path: &std::path::Path) {
    let conn = Connection::open(path).unwrap();
    divyield::db::init(&conn).unwrap();
    conn.execute_batch(
        "INSERT INTO settings (key, value) VALUES ('account_free_cash', '100.5');
         INSERT INTO settings (key, value) VALUES ('account_total_cash', '1000.0');
         INSERT INTO holdings (provider, external_id, ticker, name, isin, currency,
                               quantity, average_price, current_price, market_value,
                               sector, industry, dividend_yield, annual_dividend)
         VALUES ('trading212', 'x1', 'AAPL', 'Apple Inc', 'US0378331005', 'USD',
                 10, 100, 150, 1500, 'Technology', 'Consumer Electronics', 1.5, 24.0);
         INSERT INTO transactions (date, ticker, type, quantity, price, amount, fees,
                                   currency, external_id, source)
         VALUES ('2024-05-01', 'AAPL', 'BUY', 10, 100, -1000, 1, 'USD', 't1', 'TRADING212');
         INSERT INTO dividend_events (ticker, declaration_date, ex_dividend_date, payment_date,
                                      amount, currency, source, status, external_id)
         VALUES ('AAPL', '2024-05-05', '2024-05-08', '2024-05-15', 25.5, 'USD',
                 'TRADING212', 'RECEIVED', 'd1');",
    )
    .unwrap();
}

#[tokio::test]
async fn portfolio_summary_matches_python_backend() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("divyield.db");
    seeded_db(&db_path);

    let app = divyield::build_router(&db_path).unwrap();
    let (status, json) = get(app, "/api/v1/portfolio").await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["total_value"], 1000.0);
    assert_eq!(json["holdings_value"], 1500.0);
    assert_eq!(json["total_invested"], 1000.0);
    assert_eq!(json["unrealized_pnl"], 500.0);
    assert_eq!(json["unrealized_pnl_percent"], 50.0);
    assert_eq!(json["free_cash"], 100.5);
    assert_eq!(json["currency"], "EUR");
    assert_eq!(json["holdings_count"], 1);
    assert!(json["last_synced"].is_null());
}

#[tokio::test]
async fn holdings_are_sorted_and_computed() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("divyield.db");
    seeded_db(&db_path);

    let app = divyield::build_router(&db_path).unwrap();
    let (status, json) = get(app, "/api/v1/holdings").await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["count"], 1);
    assert_eq!(json["total_market_value"], 1500.0);
    let holding = &json["holdings"][0];
    assert_eq!(holding["ticker"], "AAPL");
    assert_eq!(holding["name"], "Apple Inc");
    assert_eq!(holding["market_value"], 1500.0);
    assert_eq!(holding["unrealized_gain"], 500.0);
    assert_eq!(holding["unrealized_gain_percent"], 50.0);
    assert_eq!(holding["dividend_yield"], 1.5);
}

#[tokio::test]
async fn closed_positions_are_derived_from_the_transaction_history() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("divyield.db");
    seeded_db(&db_path);
    {
        let conn = Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "INSERT INTO transactions (date, ticker, type, quantity, price, amount, currency, source)
             VALUES ('2024-06-01', 'MSFT', 'BUY', 5, 200, -1000, 'USD', 'TRADING212');
             INSERT INTO transactions (date, ticker, type, quantity, price, amount, currency, source)
             VALUES ('2024-07-01', 'MSFT', 'SELL', 5, 250, 1250, 'USD', 'TRADING212');
             INSERT INTO transactions (date, ticker, type, quantity, price, amount, currency, source)
             VALUES ('2024-08-01', 'BMW', 'BUY', 2, 50, -100, 'EUR', 'TRADING212');
             INSERT INTO transactions (date, ticker, type, quantity, price, amount, currency, source)
             VALUES ('2024-09-01', 'BMW', 'SELL', 2, 0, 0, 'EUR', 'TRADING212');",
        )
        .unwrap();
    }

    let app = divyield::build_router(&db_path).unwrap();
    let (status, json) = get(app, "/api/v1/holdings/closed").await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["count"], 2);
    let position = &json["positions"][1];
    assert_eq!(position["ticker"], "MSFT");
    assert_eq!(position["name"], "MSFT");
    assert_eq!(position["shares"], 0.0);
    assert_eq!(position["average_buy_price"], 200.0);
    assert_eq!(position["average_sell_price"], 250.0);
    assert_eq!(position["cost_basis"], 1000.0);
    assert_eq!(position["realized_pnl"], 250.0);
    assert_eq!(position["realized_pnl_percent"], 25.0);
    assert_eq!(position["currency"], "EUR");
    assert_eq!(position["closed_at"], "2024-07-01");

    // A sell without a price leaves the realised result unknown.
    let unknown = &json["positions"][0];
    assert_eq!(unknown["ticker"], "BMW");
    assert_eq!(unknown["cost_basis"], 100.0);
    assert!(unknown["realized_pnl"].is_null());
    assert!(unknown["realized_pnl_percent"].is_null());
    assert!(unknown["average_sell_price"].is_null());
}

#[tokio::test]
async fn transactions_paginate_and_filter() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("divyield.db");
    seeded_db(&db_path);

    let app = divyield::build_router(&db_path).unwrap();
    let (status, json) = get(app, "/api/v1/transactions?limit=10&offset=0").await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["total_count"], 1);
    assert_eq!(json["limit"], 10);
    assert_eq!(json["offset"], 0);
    assert_eq!(json["transactions"][0]["type"], "BUY");
    assert_eq!(json["transactions"][0]["amount"], -1000.0);

    let app = divyield::build_router(&db_path).unwrap();
    let (_, json) = get(app, "/api/v1/transactions?ticker=ZZZ").await;
    assert_eq!(json["total_count"], 0);
}

#[tokio::test]
async fn invalid_query_parameters_return_fastapi_422() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("divyield.db");
    seeded_db(&db_path);

    let app = divyield::build_router(&db_path).unwrap();
    let (status, json) = get(app, "/api/v1/transactions?limit=0").await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(json["detail"][0]["type"], "greater_than_equal");
    assert_eq!(json["detail"][0]["loc"][1], "limit");
    assert_eq!(json["detail"][0]["input"], "0");
}

#[tokio::test]
async fn dividends_and_calendar_split_received_from_expected() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("divyield.db");
    seeded_db(&db_path);
    {
        let conn = Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "INSERT INTO dividend_events (ticker, payment_date, amount, currency, source, status, external_id)
             VALUES ('MSFT', '2026-04-01', 10.0, 'USD', 'EODHD', 'EXPECTED', 'd2');",
        )
        .unwrap();
    }

    let app = divyield::build_router(&db_path).unwrap();
    let (status, json) = get(app, "/api/v1/dividends").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["count"], 1);
    assert_eq!(json["total_amount"], 25.5);
    assert_eq!(json["dividends"][0]["company_name"], "Apple Inc");
    assert_eq!(json["dividends"][0]["currency"], "USD");

    let app = divyield::build_router(&db_path).unwrap();
    let (_, json) = get(app, "/api/v1/dividends/expected").await;
    assert_eq!(json["count"], 1);
    assert_eq!(json["total_amount"], 10.0);

    let app = divyield::build_router(&db_path).unwrap();
    let (_, json) = get(app, "/api/v1/calendar").await;
    assert_eq!(json["count"], 2);
    assert_eq!(json["total_received"], 25.5);
    assert_eq!(json["total_expected"], 10.0);
    assert_eq!(json["total_amount"], 35.5);
}

#[tokio::test]
async fn analytics_overview_and_diversification_match_python_backend() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("divyield.db");
    seeded_db(&db_path);

    let app = divyield::build_router(&db_path).unwrap();
    let (status, json) = get(app, "/api/v1/analytics/overview").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["total_portfolio_value"], 1500.0);
    assert_eq!(json["total_invested"], 1000.0);
    assert_eq!(json["total_unrealized_pnl"], 500.0);
    assert_eq!(json["total_annual_dividend"], 24.0);
    assert_eq!(json["portfolio_yield"], 1.6);
    assert_eq!(json["yield_on_cost"], 2.4);
    assert_eq!(json["top1_concentration"], 100.0);
    assert_eq!(
        json["single_stock_warnings"][0],
        "AAPL represents 100.0% of total portfolio (exceeds 15% concentration safety guideline)"
    );
    assert_eq!(json["holdings_concentration"][0]["ticker"], "AAPL");
    assert_eq!(json["frequency_breakdown"][0]["frequency"], "Quarterly");
    assert_eq!(json["income_by_holding"][0]["percentage_of_total_income"], 100.0);

    let app = divyield::build_router(&db_path).unwrap();
    let (status, json) = get(app, "/api/v1/analytics/diversification").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["overall_score"], 11);
    assert_eq!(json["rating"], "High Risk / Concentrated");
    assert_eq!(json["hhi_index"], 10000.0);
    assert_eq!(json["effective_holdings"], 1.0);
    assert_eq!(json["total_holdings_count"], 1);
    assert_eq!(json["total_sectors_count"], 1);
    // AAPL ends with "L", so the Python ticker-suffix heuristic calls it UK.
    assert_eq!(json["geographic_exposure"][0]["region"], "United Kingdom");
}
