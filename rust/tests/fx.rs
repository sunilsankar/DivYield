//! Port of backend/tests/test_fx_and_calendar.py (FX rate derivation).

use std::collections::HashMap;

use divyield::services::t212_sync::derive_fx_rates;
use serde_json::json;

fn metadata(entries: &[(&str, &str)]) -> HashMap<String, serde_json::Value> {
    entries
        .iter()
        .map(|(ticker, currency)| {
            (
                ticker.to_string(),
                json!({"ticker": ticker, "currencyCode": currency}),
            )
        })
        .collect()
}

#[test]
fn derives_fx_rates_from_local_vs_eur_pnl() {
    let meta = metadata(&[
        ("AAPL_US_EQ", "USD"),
        ("NESF_GB_EQ", "GBX"),
        ("ASML_NL_EQ", "EUR"),
    ]);
    let portfolio = vec![
        json!({"ticker": "AAPL_US_EQ", "quantity": 10.0, "averagePrice": 100.0,
               "currentPrice": 110.0, "ppl": 90.0, "fxPpl": 0.0}),
        json!({"ticker": "NESF_GB_EQ", "quantity": 100.0, "averagePrice": 100.0,
               "currentPrice": 110.0, "ppl": 11.75, "fxPpl": 0.0}),
        json!({"ticker": "ASML_NL_EQ", "quantity": 5.0, "averagePrice": 700.0,
               "currentPrice": 750.0, "ppl": 250.0, "fxPpl": 0.0}),
    ];

    let rates = derive_fx_rates(&portfolio, &meta, "EUR");

    assert_eq!(rates["EUR"], 1.0);
    assert!((rates["USD"] - 0.90).abs() < 0.001);
    assert!((rates["GBX"] - 0.01175).abs() < 0.0001);
    assert!((rates["GBP"] - 1.175).abs() < 0.01);
}

#[test]
fn falls_back_to_default_rates_without_local_pnl() {
    let meta = metadata(&[("NEW_US_EQ", "USD")]);
    let portfolio = vec![json!({"ticker": "NEW_US_EQ", "quantity": 10.0, "averagePrice": 100.0,
                                "currentPrice": 100.0, "ppl": 0.0, "fxPpl": 0.0})];

    let rates = derive_fx_rates(&portfolio, &meta, "EUR");

    assert_eq!(rates["EUR"], 1.0);
    assert!(rates["USD"] > 0.0);
    assert!(rates.contains_key("GBX"));
    assert!(rates.contains_key("GBP"));
}
