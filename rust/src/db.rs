use std::path::Path;

use r2d2::Pool;
use r2d2_sqlite::SqliteConnectionManager;
use rusqlite::{params, Connection};

pub type DbPool = Pool<SqliteConnectionManager>;

/// Same schema the Python backend creates, so both can share one SQLite file.
pub const SCHEMA_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS holdings (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    provider TEXT NOT NULL DEFAULT 'trading212',
    external_id TEXT,
    ticker TEXT,
    name TEXT,
    isin TEXT,
    currency TEXT,
    quantity REAL NOT NULL DEFAULT 0,
    average_price REAL DEFAULT 0,
    current_price REAL DEFAULT 0,
    market_value REAL DEFAULT 0,
    sector TEXT,
    industry TEXT,
    dividend_yield REAL DEFAULT 0,
    annual_dividend REAL DEFAULT 0,
    payout_frequency TEXT,
    div_growth_1y REAL,
    div_growth_5y REAL,
    div_growth_history TEXT,
    fx_rate REAL DEFAULT 1.0,
    updated_at TEXT DEFAULT CURRENT_TIMESTAMP,
    UNIQUE(provider, external_id)
);

CREATE TABLE IF NOT EXISTS transactions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    date TEXT NOT NULL,
    ticker TEXT,
    type TEXT NOT NULL,
    quantity REAL DEFAULT 0,
    price REAL DEFAULT 0,
    amount REAL DEFAULT 0,
    fees REAL DEFAULT 0,
    currency TEXT DEFAULT 'EUR',
    external_id TEXT UNIQUE,
    source TEXT NOT NULL DEFAULT 'TRADING212',
    notes TEXT,
    synced_at TEXT DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX IF NOT EXISTS idx_transactions_ticker ON transactions(ticker);
CREATE INDEX IF NOT EXISTS idx_transactions_date ON transactions(date);
CREATE INDEX IF NOT EXISTS idx_transactions_type_date ON transactions(type, date DESC);

CREATE TABLE IF NOT EXISTS dividend_events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    ticker TEXT NOT NULL,
    declaration_date TEXT,
    ex_dividend_date TEXT,
    record_date TEXT,
    payment_date TEXT,
    amount REAL,
    currency TEXT,
    source TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'EXPECTED',
    external_id TEXT,
    updated_at TEXT DEFAULT CURRENT_TIMESTAMP,
    UNIQUE(source, external_id)
);
CREATE INDEX IF NOT EXISTS idx_dividend_events_ticker ON dividend_events(ticker);
CREATE INDEX IF NOT EXISTS idx_dividend_events_payment_date ON dividend_events(payment_date);
CREATE INDEX IF NOT EXISTS idx_dividend_events_status_date ON dividend_events(status, payment_date DESC);
CREATE INDEX IF NOT EXISTS idx_holdings_qty_market_val ON holdings(quantity, market_value DESC);

CREATE TABLE IF NOT EXISTS sync_log (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    provider TEXT NOT NULL,
    entity_type TEXT NOT NULL DEFAULT 'SYNC_RUN',
    external_id TEXT,
    status TEXT DEFAULT 'SUCCESS',
    items_synced INTEGER DEFAULT 0,
    error_message TEXT,
    synced_at TEXT DEFAULT CURRENT_TIMESTAMP,
    UNIQUE(provider, entity_type, external_id)
);

CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS cash_interest (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    period_start TEXT NOT NULL,
    period_end TEXT NOT NULL,
    average_balance REAL NOT NULL,
    annual_rate REAL NOT NULL,
    interest_earned REAL NOT NULL,
    source TEXT NOT NULL DEFAULT 'TRADING212',
    notes TEXT,
    created_at TEXT DEFAULT CURRENT_TIMESTAMP,
    UNIQUE(source, period_start, period_end)
);
CREATE INDEX IF NOT EXISTS idx_cash_interest_period_end ON cash_interest(period_end);

CREATE TABLE IF NOT EXISTS instrument_mappings (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    trading212_ticker TEXT UNIQUE NOT NULL,
    yahoo_ticker TEXT NOT NULL,
    confidence TEXT DEFAULT 'AUTO',
    updated_at TEXT DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX IF NOT EXISTS idx_mappings_t212 ON instrument_mappings(trading212_ticker);

CREATE TABLE IF NOT EXISTS sync_jobs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    source TEXT NOT NULL DEFAULT 'MANUAL',
    status TEXT NOT NULL DEFAULT 'RUNNING',
    lease_expires_at REAL,
    error_message TEXT,
    created_at TEXT DEFAULT CURRENT_TIMESTAMP,
    updated_at TEXT DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX IF NOT EXISTS idx_sync_jobs_status ON sync_jobs(status);

CREATE TABLE IF NOT EXISTS portfolio_snapshots (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    snap_date TEXT NOT NULL,
    ticker TEXT NOT NULL,
    name TEXT,
    quantity REAL NOT NULL DEFAULT 0,
    price REAL DEFAULT 0,
    market_value REAL DEFAULT 0,
    sector TEXT,
    currency TEXT,
    UNIQUE(snap_date, ticker)
);
CREATE INDEX IF NOT EXISTS idx_snapshots_date ON portfolio_snapshots(snap_date);
"#;

pub const DEFAULT_SETTINGS: [(&str, &str); 4] = [
    ("base_currency", "EUR"),
    ("tax_jurisdiction", "NL"),
    ("sync_frequency", "manual"),
    ("diagnostics_enabled", "false"),
];

/// Opens a WAL-mode SQLite pool. The journal mode is persisted in the file, so it
/// only has to be set once per database.
pub fn pool(db_path: &Path) -> Result<DbPool, Box<dyn std::error::Error>> {
    let manager = SqliteConnectionManager::file(db_path)
        .with_init(|conn| conn.pragma_update(None, "foreign_keys", "ON"));
    let pool = Pool::builder().max_size(4).build(manager)?;
    let conn = pool.get()?;
    conn.query_row("PRAGMA journal_mode=WAL", [], |_| Ok(()))?;
    init(&conn)?;
    Ok(pool)
}

/// Creates the schema and brings older databases up to date.
pub fn init(conn: &Connection) -> Result<(), Box<dyn std::error::Error>> {
    conn.execute_batch(SCHEMA_SQL)?;

    for (table, column, definition) in [
        ("holdings", "sector", "TEXT"),
        ("holdings", "industry", "TEXT"),
        ("holdings", "dividend_yield", "REAL DEFAULT 0"),
        ("holdings", "annual_dividend", "REAL DEFAULT 0"),
        ("holdings", "payout_frequency", "TEXT"),
        ("holdings", "div_growth_1y", "REAL"),
        ("holdings", "div_growth_5y", "REAL"),
        ("holdings", "div_growth_history", "TEXT"),
        ("holdings", "fx_rate", "REAL DEFAULT 1.0"),
        ("sync_log", "status", "TEXT DEFAULT 'SUCCESS'"),
        ("sync_log", "items_synced", "INTEGER DEFAULT 0"),
        ("sync_log", "error_message", "TEXT"),
    ] {
        ensure_column(conn, table, column, definition)?;
    }

    ensure_nullable_ticker(conn)?;

    for (key, value) in DEFAULT_SETTINGS {
        conn.execute(
            "INSERT OR IGNORE INTO settings (key, value) VALUES (?, ?)",
            params![key, value],
        )?;
    }
    Ok(())
}

/// Reads a setting, falling back to the default when it is not stored.
pub fn setting(conn: &Connection, key: &str, default: &str) -> String {
    setting_opt(conn, key).unwrap_or_else(|| default.to_string())
}

/// Reads a setting, returning None when it is not stored.
pub fn setting_opt(conn: &Connection, key: &str) -> Option<String> {
    conn.query_row(
        "SELECT value FROM settings WHERE key = ?;",
        params![key],
        |row| row.get::<_, String>(0),
    )
    .ok()
}

/// Reads a numeric setting, falling back to the default when it is missing or blank.
pub fn setting_f64(conn: &Connection, key: &str, default: f64) -> f64 {
    setting_opt(conn, key)
        .and_then(|value| value.parse::<f64>().ok())
        .unwrap_or(default)
}

/// Stores a setting, replacing an existing value.
pub fn set_setting(conn: &Connection, key: &str, value: &str) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO settings (key, value) VALUES (?, ?)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value;",
        params![key, value],
    )?;
    Ok(())
}

/// Removes a setting.
pub fn delete_setting(conn: &Connection, key: &str) -> rusqlite::Result<()> {
    conn.execute("DELETE FROM settings WHERE key = ?;", params![key])?;
    Ok(())
}

/// True when a sync lease is still held by a running job.
pub fn is_sync_job_active(conn: &Connection) -> bool {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0);
    conn.query_row(
        "SELECT id FROM sync_jobs WHERE status = 'RUNNING' AND lease_expires_at > ? LIMIT 1;",
        params![now],
        |_| Ok(()),
    )
    .is_ok()
}

/// Try to take the single-row sync lease. Returns the job id, or None when a
/// job is already running.
pub fn try_acquire_sync_job(conn: &mut Connection, source: &str, lease_seconds: i64) -> Option<i64> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0);
    let tx = conn.transaction().ok()?;
    tx.execute(
        "UPDATE sync_jobs SET status = 'FAILED', error_message = 'lease_expired', updated_at = CURRENT_TIMESTAMP
         WHERE status = 'RUNNING' AND lease_expires_at <= ?;",
        params![now],
    )
    .ok()?;
    let running: Option<i64> = tx
        .query_row(
            "SELECT id FROM sync_jobs WHERE status = 'RUNNING' AND lease_expires_at > ? LIMIT 1;",
            params![now],
            |r| r.get(0),
        )
        .ok();
    if running.is_some() {
        let _ = tx.commit();
        return None;
    }
    tx.execute(
        "INSERT INTO sync_jobs (source, status, lease_expires_at) VALUES (?, 'RUNNING', ?);",
        params![source, now + lease_seconds as f64],
    )
    .ok()?;
    let job_id = tx.last_insert_rowid();
    let _ = tx.commit();
    Some(job_id)
}

/// Release the sync lease.
pub fn release_sync_job(conn: &Connection, job_id: i64, status: &str, error_message: Option<&str>) {
    let _ = conn.execute(
        "UPDATE sync_jobs SET status = ?, error_message = ?, lease_expires_at = NULL, updated_at = CURRENT_TIMESTAMP
         WHERE id = ?;",
        params![status, error_message, job_id],
    );
}

/// Clears all records and restores the default settings.
pub fn reset_database(conn: &Connection) -> rusqlite::Result<()> {    for table in [
        "holdings",
        "transactions",
        "dividend_events",
        "cash_interest",
        "sync_log",
        "instrument_mappings",
        "sync_jobs",
        "settings",
    ] {
        conn.execute(&format!("DELETE FROM {table};"), [])?;
    }
    for (key, value) in DEFAULT_SETTINGS {
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?, ?);",
            params![key, value],
        )?;
    }
    Ok(())
}

/// Adds a column to a table that predates it.
fn ensure_column(
    conn: &Connection,
    table: &str,
    column: &str,
    definition: &str,
) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table});"))?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let name: String = row.get(1)?;
        if name == column {
            return Ok(());
        }
    }
    conn.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {column} {definition};"))?;
    Ok(())
}

/// Rebuilds the transactions table when an old database made `ticker` NOT NULL,
/// which breaks cash and interest rows.
fn ensure_nullable_ticker(conn: &Connection) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare("PRAGMA table_info(transactions);")?;
    let mut rows = stmt.query([])?;
    let mut not_null = false;
    while let Some(row) = rows.next()? {
        let name: String = row.get(1)?;
        if name == "ticker" {
            not_null = row.get(3)?;
        }
    }
    drop(rows);
    drop(stmt);

    if !not_null {
        return Ok(());
    }

    conn.execute_batch(
        "ALTER TABLE transactions RENAME COLUMN ticker TO ticker_old;
         CREATE TABLE transactions_new (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             date TEXT NOT NULL,
             ticker TEXT,
             type TEXT NOT NULL,
             quantity REAL DEFAULT 0,
             price REAL DEFAULT 0,
             amount REAL DEFAULT 0,
             fees REAL DEFAULT 0,
             currency TEXT DEFAULT 'EUR',
             external_id TEXT UNIQUE,
             source TEXT NOT NULL DEFAULT 'TRADING212',
             notes TEXT,
             synced_at TEXT DEFAULT CURRENT_TIMESTAMP
         );
         INSERT INTO transactions_new
           (id, date, ticker, type, quantity, price, amount, fees, currency, external_id, source, notes, synced_at)
         SELECT id, date, ticker_old, type, quantity, price, amount, fees, currency, external_id, source, notes, synced_at
         FROM transactions;
         DROP TABLE transactions;
         ALTER TABLE transactions_new RENAME TO transactions;
         CREATE INDEX IF NOT EXISTS idx_transactions_ticker ON transactions(ticker);
         CREATE INDEX IF NOT EXISTS idx_transactions_date ON transactions(date);",
    )
}
