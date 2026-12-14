//! The future investment discovery sync must not start without credentials.
//!
//! A second test would race on the process-wide DIVYIELD_DATA_DIR, so this
//! file holds a single test.

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use http_body_util::BodyExt;
use tower::ServiceExt;

#[tokio::test]
async fn discovery_needs_trading212_credentials() {
    let dir = tempfile::tempdir().unwrap();
    std::env::set_var("DIVYIELD_DATA_DIR", dir.path());

    let app = divyield::build_router(&dir.path().join("discovery.db")).unwrap();
    let res = app
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/instruments/discover")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    assert!(String::from_utf8_lossy(&body).contains("credentials"));
}
