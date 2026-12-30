#[test]
fn init_creates_schema_and_default_settings() {
    let dir = tempfile::tempdir().unwrap();
    let pool = divyield::db::pool(&dir.path().join("divyield.db")).unwrap();
    let conn = pool.get().unwrap();

    let tables: Vec<String> = conn
        .prepare("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name")
        .unwrap()
        .query_map([], |row| row.get::<_, String>(0))
        .unwrap()
        .map(|row| row.unwrap())
        .collect();

    for expected in [
        "cash_interest",
        "dividend_events",
        "holdings",
        "instrument_mappings",
        "settings",
        "sync_jobs",
        "sync_log",
        "transactions",
    ] {
        assert!(tables.contains(&expected.to_string()), "missing table {expected}");
    }

    let base_currency: String = conn
        .query_row(
            "SELECT value FROM settings WHERE key = 'base_currency'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(base_currency, "EUR");

    let diagnostics_enabled: String = conn
        .query_row(
            "SELECT value FROM settings WHERE key = 'diagnostics_enabled'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(diagnostics_enabled, "false");
}

#[test]
fn init_is_idempotent() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("divyield.db");

    let pool = divyield::db::pool(&path).unwrap();
    pool.get()
        .unwrap()
        .execute("INSERT INTO holdings (ticker, quantity) VALUES ('AAPL', 2)", [])
        .unwrap();
    drop(pool);

    let pool = divyield::db::pool(&path).unwrap();
    let count: i64 = pool
        .get()
        .unwrap()
        .query_row("SELECT COUNT(*) FROM holdings", [], |row| row.get(0))
        .unwrap();
    assert_eq!(count, 1);

    let cols: Vec<String> = pool
        .get()
        .unwrap()
        .prepare("PRAGMA table_info(holdings)")
        .unwrap()
        .query_map([], |row| row.get::<_, String>(1))
        .unwrap()
        .map(|row| row.unwrap())
        .collect();
    for expected in ["div_growth_1y", "div_growth_5y", "div_growth_history"] {
        assert!(cols.contains(&expected.to_string()), "missing holdings column {expected}");
    }
}

