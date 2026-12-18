//! Read-only security compliance for the Trading 212 provider (port of
//! backend/tests/test_trading212_readonly.py).

use divyield::providers::trading212::{Trading212Client, FORBIDDEN_OPERATIONS, READ_ALLOWLIST};

#[test]
fn allowlist_contains_only_read_endpoints() {
    for endpoint in READ_ALLOWLIST {
        assert!(
            endpoint.starts_with("/api/v0/equity/") || endpoint.starts_with("/api/v0/history/"),
            "unexpected endpoint in the allowlist: {endpoint}"
        );
        for forbidden in ["order/place", "order/cancel", "order/modify", "transfer"] {
            assert!(
                !endpoint.to_lowercase().contains(forbidden),
                "forbidden term '{forbidden}' in allowlist entry {endpoint}"
            );
        }
    }
}

#[test]
fn forbidden_operations_list_is_complete() {
    for term in ["buy", "sell", "place_order", "cancel_order"] {
        assert!(
            FORBIDDEN_OPERATIONS.contains(&term),
            "mutation operation '{term}' is not forbidden"
        );
    }
}

#[tokio::test]
async fn mutating_paths_are_rejected_before_any_request() {
    let mut client = Trading212Client::new("key", Some("secret"), "live");
    for path in [
        "/api/v0/equity/orders/place",
        "/api/v0/equity/account/buy",
        "/api/v0/equity/transfer",
        "/api/v0/equity/portfolio/sell",
    ] {
        let error = client.request(path, &[]).await.unwrap_err();
        assert!(
            error.contains("Security violation"),
            "path {path} was not rejected: {error}"
        );
    }
}
