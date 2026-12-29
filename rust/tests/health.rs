use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use tower::ServiceExt;

#[tokio::test]
async fn health_reports_ok_against_sqlite() {
    let dir = tempfile::tempdir().unwrap();
    let app = divyield::build_router(&dir.path().join("divyield.db")).unwrap();

    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();

    assert_eq!(json["status"], "ok");
    assert_eq!(json["app"], "DivYield");
    assert_eq!(json["database"], "ok");
    assert_eq!(json["diagnostics_enabled"], false);
    assert!(json.get("log_exists").is_some());
    assert!(json["timestamp"].as_str().unwrap().ends_with("+00:00"));
}

#[tokio::test]
async fn unknown_api_path_returns_json_404() {
    let dir = tempfile::tempdir().unwrap();
    let app = divyield::build_router(&dir.path().join("divyield.db")).unwrap();

    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/nope")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(res.status(), StatusCode::NOT_FOUND);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["detail"], "API route not found");
}

#[tokio::test]
async fn root_serves_embedded_frontend() {
    let dir = tempfile::tempdir().unwrap();
    let app = divyield::build_router(&dir.path().join("divyield.db")).unwrap();

    let res = app
        .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
        .await
        .unwrap();

    assert_eq!(res.status(), StatusCode::OK);
    let content_type = res.headers().get("content-type").unwrap().clone();
    assert!(content_type.to_str().unwrap().starts_with("text/html"));
}
