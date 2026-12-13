use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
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

/// One flow in one test: the app password lives in a process-wide data dir, so
/// the states of the separate steps cannot run in parallel.
#[tokio::test]
async fn security_lock_flow() {
    let dir = tempfile::tempdir().unwrap();
    std::env::set_var("DIVYIELD_DATA_DIR", dir.path());
    std::env::set_var("DIVYIELD_NO_KEYRING", "1");

    let db_path = dir.path().join("divyield.db");
    divyield::db::init(&rusqlite::Connection::open(&db_path).unwrap()).unwrap();

    let app = divyield::build_router(&db_path).unwrap();
    let (status, json) = get(app, "/api/v1/security/status").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json, serde_json::json!({ "is_password_set": false }));

    let app = divyield::build_router(&db_path).unwrap();
    let (status, json) = post(
        app,
        "/api/v1/security/set",
        serde_json::json!({ "password": "secretPassword123" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["success"], true);

    let app = divyield::build_router(&db_path).unwrap();
    let (status, json) = get(app, "/api/v1/security/status").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json, serde_json::json!({ "is_password_set": true }));

    let app = divyield::build_router(&db_path).unwrap();
    let (status, json) = post(
        app,
        "/api/v1/security/verify",
        serde_json::json!({ "password": "wrong" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json, serde_json::json!({ "valid": false }));

    let app = divyield::build_router(&db_path).unwrap();
    let (status, json) = post(
        app,
        "/api/v1/security/verify",
        serde_json::json!({ "password": "secretPassword123" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json, serde_json::json!({ "valid": true }));

    let app = divyield::build_router(&db_path).unwrap();
    let (status, _json) = post(
        app,
        "/api/v1/security/remove",
        serde_json::json!({ "current_password": "wrong" }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let app = divyield::build_router(&db_path).unwrap();
    let (status, json) = post(
        app,
        "/api/v1/security/remove",
        serde_json::json!({ "current_password": "secretPassword123" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["success"], true);

    let app = divyield::build_router(&db_path).unwrap();
    let (status, json) = get(app, "/api/v1/security/status").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json, serde_json::json!({ "is_password_set": false }));
}
