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

async fn post_csv(app: axum::Router, uri: &str, payload: &str) -> (StatusCode, serde_json::Value) {
    let res = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(uri)
                .header("content-type", "text/csv")
                .body(Body::from(payload.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = res.status();
    let body = res.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&body).unwrap())
}

fn db(path: &std::path::Path) -> Connection {
    let conn = Connection::open(path).unwrap();
    divyield::db::init(&conn).unwrap();
    conn
}

#[tokio::test]
async fn cash_interest_estimate_is_persisted_and_listed() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("divyield.db");
    db(&db_path);

    let app = divyield::build_router(&db_path).unwrap();
    let (status, json) = post(
        app,
        "/api/v1/data-tools/cash-interest/estimate",
        serde_json::json!({
            "average_balance": 10000.0,
            "annual_rate_percent": 3.0,
            "period_start": "2025-01-01",
            "period_end": "2025-04-01",
            "notes": "Test savings"
        }),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["days"], 91);
    assert_eq!(json["source"], "MANUAL");
    let interest = json["interest_earned"].as_f64().unwrap();
    assert!(interest > 70.0 && interest < 80.0, "interest was {interest}");

    let app = divyield::build_router(&db_path).unwrap();
    let (status, json) = get(app, "/api/v1/data-tools/cash-interest").await;
    assert_eq!(status, StatusCode::OK);
    assert!(json["total_interest_ytd"].is_number());
    let notes: Vec<String> = json["periods"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["notes"].as_str().unwrap_or_default().to_string())
        .collect();
    assert!(notes.iter().any(|value| value == "Test savings"));
}

#[tokio::test]
async fn cash_interest_rejects_a_negative_balance() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("divyield.db");
    db(&db_path);

    let app = divyield::build_router(&db_path).unwrap();
    let (status, _json) = post(
        app,
        "/api/v1/data-tools/cash-interest/estimate",
        serde_json::json!({ "average_balance": -100.0, "annual_rate_percent": 2.0 }),
    )
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn manual_holding_and_transaction_are_saved() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("divyield.db");
    db(&db_path);

    let app = divyield::build_router(&db_path).unwrap();
    let (status, json) = post(
        app,
        "/api/v1/data-tools/manual-holdings",
        serde_json::json!({
            "ticker": "END_HOLD",
            "quantity": 25,
            "average_price": 75.0,
            "name": "End-to-end Holding",
            "sector": "Healthcare",
            "annual_dividend": 50.0
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["success"], true);
    assert!(json["message"].as_str().unwrap().contains("END_HOLD"));

    let conn = db(&db_path);
    let (ticker, market_value): (String, f64) = conn
        .query_row(
            "SELECT ticker, market_value FROM holdings WHERE ticker = 'END_HOLD';",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(ticker, "END_HOLD");
    assert_eq!(market_value, 1875.0);

    let app = divyield::build_router(&db_path).unwrap();
    let (status, json) = post(
        app,
        "/api/v1/data-tools/manual-transactions",
        serde_json::json!({
            "ticker": "END_HOLD",
            "type": "DIVIDEND",
            "amount": 12.50,
            "currency": "EUR",
            "notes": "End-to-end dividend"
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["success"], true);
    assert!(json["message"].as_str().unwrap().contains("END_HOLD"));

    let conn = db(&db_path);
    let (kind, amount, source): (String, f64, String) = conn
        .query_row(
            "SELECT type, amount, source FROM transactions WHERE ticker = 'END_HOLD';",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert_eq!(kind, "DIVIDEND");
    assert_eq!(amount, 12.5);
    assert_eq!(source, "MANUAL");
}

#[tokio::test]
async fn manual_transaction_rejects_an_unknown_type() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("divyield.db");
    db(&db_path);

    let app = divyield::build_router(&db_path).unwrap();
    let (status, _json) = post(
        app,
        "/api/v1/data-tools/manual-transactions",
        serde_json::json!({ "type": "INVALID_TYPE", "amount": 10.0, "currency": "EUR" }),
    )
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn csv_import_and_export_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("divyield.db");
    db(&db_path);

    let body = "date,type,ticker,price,quantity,amount,currency,notes\n2025-08-01,DIVIDEND,END_TX_CSV,0,0,42.50,EUR,Endpoint import test\n";

    let app = divyield::build_router(&db_path).unwrap();
    let (status, json) = post_csv(app, "/api/v1/data-tools/import.csv?dataset=transactions", body).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["success"], true);
    assert_eq!(json["message"], "Imported 1 transactions record(s).");

    let app = divyield::build_router(&db_path).unwrap();
    let (status, json) = get(app, "/api/v1/transactions").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["total_count"], 1);
    assert_eq!(json["transactions"][0]["ticker"], "END_TX_CSV");
    assert_eq!(json["transactions"][0]["amount"], 42.5);
}

#[tokio::test]
async fn csv_import_rejects_missing_headers() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("divyield.db");
    db(&db_path);

    let app = divyield::build_router(&db_path).unwrap();
    let (status, json) = post_csv(app, "/api/v1/data-tools/import.csv?dataset=holdings", "ticker,name\nFOO,Bar").await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(json["detail"].as_str().unwrap().contains("Missing required headers"));
}

#[tokio::test]
async fn csv_export_rejects_an_unknown_dataset() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("divyield.db");
    db(&db_path);

    let app = divyield::build_router(&db_path).unwrap();
    let (status, _json) = get(app, "/api/v1/data-tools/export.csv?dataset=nope").await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}
