use axum::body::Body;
use axum::http::{Request, StatusCode};
use tower::ServiceExt;

#[tokio::test]
async fn dev_origin_is_allowed_and_credentials_enabled() {
    let dir = tempfile::tempdir().unwrap();
    let app = divyield::build_router(&dir.path().join("divyield.db")).unwrap();

    let res = app
        .oneshot(
            Request::builder()
                .method("OPTIONS")
                .uri("/api/v1/holdings")
                .header("origin", "http://localhost:5173")
                .header("access-control-request-method", "GET")
                .header("access-control-request-headers", "content-type")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(
        res.headers()
            .get("access-control-allow-origin")
            .unwrap()
            .to_str()
            .unwrap(),
        "http://localhost:5173"
    );
    assert_eq!(
        res.headers()
            .get("access-control-allow-credentials")
            .unwrap()
            .to_str()
            .unwrap(),
        "true"
    );
    assert!(res.headers().contains_key("access-control-allow-methods"));
}

#[tokio::test]
async fn unknown_origin_is_not_allowed() {
    let dir = tempfile::tempdir().unwrap();
    let app = divyield::build_router(&dir.path().join("divyield.db")).unwrap();

    let res = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/holdings")
                .header("origin", "https://evil.example")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert!(!res.headers().contains_key("access-control-allow-origin"));
}
