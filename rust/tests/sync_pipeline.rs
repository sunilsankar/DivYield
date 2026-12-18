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

fn db(path: &std::path::Path) -> Connection {
    let conn = Connection::open(path).unwrap();
    divyield::db::init(&conn).unwrap();
    conn
}

#[tokio::test]
async fn sync_settings_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("divyield.db");
    db(&db_path);

    let app = divyield::build_router(&db_path).unwrap();
    let (status, json) = get(app, "/api/v1/sync/settings").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["sync_frequency"], "manual");

    let app = divyield::build_router(&db_path).unwrap();
    let (status, json) = post(
        app,
        "/api/v1/sync/settings",
        serde_json::json!({ "sync_frequency": "daily" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["sync_frequency"], "daily");

    let app = divyield::build_router(&db_path).unwrap();
    let (status, json) = get(app, "/api/v1/sync/settings").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["sync_frequency"], "daily");

    let app = divyield::build_router(&db_path).unwrap();
    let (status, _json) = post(
        app,
        "/api/v1/sync/settings",
        serde_json::json!({ "sync_frequency": "hourly" }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn an_active_sync_lease_blocks_a_second_run() {
    let dir = tempfile::tempdir().unwrap();
    // No Trading 212 credentials in this data dir, so a run that slips through
    // the lease check would stop at "not_configured" instead of hitting the API.
    std::env::set_var("DIVYIELD_DATA_DIR", dir.path());

    let db_path = dir.path().join("divyield.db");
    let mut conn = db(&db_path);

    let job_id = divyield::db::try_acquire_sync_job(&mut conn, "AUTO", 600).unwrap();
    assert!(divyield::db::is_sync_job_active(&conn));

    let app = divyield::build_router(&db_path).unwrap();
    let (status, _json) = post(app.clone(), "/api/v1/sync", serde_json::json!({})).await;
    assert_eq!(status, StatusCode::OK);

    // The lease check happens in the background worker. The lease is still
    // held here, so `is_syncing` stays true - wait for the result instead.
    let mut result = serde_json::Value::Null;
    for _ in 0..100 {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        let (_, status_json) = get(app.clone(), "/api/v1/sync/status").await;
        if !status_json["last_result"].is_null() {
            result = status_json["last_result"].clone();
            break;
        }
    }
    assert_eq!(result["success"], false);
    assert_eq!(result["status"], "already_running");
    assert_eq!(result["error"], "concurrent_sync_blocked");

    divyield::db::release_sync_job(&conn, job_id, "COMPLETED", None);
    assert!(!divyield::db::is_sync_job_active(&conn));
}
