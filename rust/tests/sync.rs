use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use tower::ServiceExt;

/// Calls the API with an optional JSON body.
async fn call(
    app: axum::Router,
    method: &str,
    uri: &str,
    body: Option<&str>,
) -> (StatusCode, serde_json::Value) {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .body(Body::from(body.unwrap_or("").to_string()))
        .unwrap();
    let res = app.oneshot(request).await.unwrap();
    let status = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let json = serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null);
    (status, json)
}

/// Waits for the background sync to finish and returns its result.
async fn wait_for_sync(app: &axum::Router) -> serde_json::Value {
    for _ in 0..100 {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        let (_, json) = call(app.clone(), "GET", "/api/v1/sync/status", None).await;
        if json["is_syncing"] == false && !json["last_result"].is_null() {
            return json["last_result"].clone();
        }
    }
    serde_json::Value::Null
}

#[tokio::test]
async fn sync_without_credentials_reports_not_configured() {
    let dir = tempfile::tempdir().unwrap();
    // Point the secret store at an empty directory: no Trading 212 credentials.
    std::env::set_var("DIVYIELD_DATA_DIR", dir.path());

    let db_path = dir.path().join("divyield.db");
    let app = divyield::build_router(&db_path).unwrap();
    let (status, json) = call(app.clone(), "POST", "/api/v1/sync", None).await;

    // The response returns immediately; the pipeline runs in the background.
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["success"], true);
    assert_eq!(json["status"], "started");

    let result = wait_for_sync(&app).await;
    assert_eq!(result["success"], false);
    assert_eq!(result["status"], "not_configured");
    assert_eq!(
        result["message"],
        "Trading 212 API credentials are not configured."
    );
    assert_eq!(result["holdings_count"], 0);
    assert!(result["last_synced"].is_null());
}

#[tokio::test]
async fn testing_credentials_without_credentials_is_a_400() {
    let dir = tempfile::tempdir().unwrap();
    std::env::set_var("DIVYIELD_DATA_DIR", dir.path());

    let db_path = dir.path().join("divyield.db");
    let app = divyield::build_router(&db_path).unwrap();
    let (status, json) = call(app, "POST", "/api/v1/credentials/trading212/test", None).await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        json["detail"],
        "No Trading 212 credentials found to test. Provide keys or save them first."
    );
}

#[tokio::test]
async fn sync_status_is_idle_when_nothing_runs() {
    let dir = tempfile::tempdir().unwrap();
    std::env::set_var("DIVYIELD_DATA_DIR", dir.path());

    let db_path = dir.path().join("divyield.db");
    let app = divyield::build_router(&db_path).unwrap();
    let (status, json) = call(app, "GET", "/api/v1/sync/status", None).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["is_syncing"], false);
    assert_eq!(json["current_step"], 0);
    assert_eq!(json["total_steps"], 0);
    assert!(json["step_message"].is_null());
}
