# DivYield — Complete Architecture, Calculations & Feature Specification

**Version:** 1.0.1 · **Last Verified Against Code:** 2026-12-30 · **Platforms:** Desktop (Tauri v2 for macOS & Windows), Local Web SPA, and Native Android (React Native / Expo)

---

## 1. Product Mission & Architectural Principles

**DivYield** is a local-first dividend and portfolio tracking application built around strict privacy, read-only brokerage access, and offline-capable analytics. It synchronizes portfolio positions, orders, cash transactions, and received dividends from **Trading 212 (read-only)** and enriches holdings with sector metadata, dividend yields, and projected payouts from **Yahoo Finance** (**EODHD is not used**).

### Non-Negotiable Constraints

1. **SQLite is the Operational Source of Truth**: Every dashboard metric, chart, projection, statement, and tax estimate reads exclusively from local SQLite (`divyield.db`). Neither Web/API routes nor UI components fetch provider data on page loads.
2. **Strict Read-Only Brokerage Integration**: Trading 212 API access is gated by an explicit GET-only endpoint allowlist and a forbidden-operation keyword scanner. No order placement, modification, cancellation, or fund transfer route exists anywhere in the backend, mobile app, or UI.
3. **No Cloud Backend or Heavy Middleware**: No Docker, PostgreSQL, Redis, Celery, or external SaaS backend is used.
4. **Honest Provider Requests**: Yahoo Finance queries use public unauthenticated JSON endpoints (`/v8/finance/chart` and `/v1/finance/search`) with an honest `User-Agent` (`DivYield/1.0.1` on desktop, `DivYield-Mobile/1.0.1` on Android), no cookie/crumb handshakes, and no anti-bot evasion.
5. **Missing Data Stays Missing**: If a closed position lacks sell prices or historical holdings lack transaction history, DivYield reports `null`/`partial` rather than inventing values.

---

## 2. System Architecture

DivYield ships two client architectures that share the same domain concepts, data schemas, and financial normalization logic:

```mermaid
flowchart TB
    subgraph Desktop["Desktop & Local Web App (Rust + Tauri v2 + React 19)"]
        Tauri["Tauri Native Shell (rust/src/lib.rs)<br/>macOS NSSavePanel + external browser links"]
        SPA["React 19 + Vite + Tailwind SPA (frontend/)<br/>Modern / Sketch UI · Light / Dark · 5 Color Themes"]
        Axum["Axum REST Server (/api/v1, bound on 127.0.0.1:port)"]
        Scheduler["In-Process Scheduler (30m tick / 24h daily)<br/>Windows schtasks --worker-once (03:00)"]
        Vault["Fernet Store (.secrets.enc + .secret.key, 0600)"]
        Logger["Rotating File Logger (divyield.log, 5 MB × 3, toggleable)"]
        RustDB[("SQLite WAL (divyield.db)<br/>9 tables + snapshots")]
    end

    subgraph Android["Native Android App (React Native + Expo 57)"]
        RN["React Native 0.86 UI (mobile/)<br/>Modern / Sketch · PIN & Biometric Lock"]
        MServices["TS Sync & Financial Engine (mobile/src/services/)"]
        SecureStore["Android Keystore / EncryptedSharedPreferences<br/>(expo-secure-store)"]
        WorkMgr["WorkManager Background Sync (24h)<br/>+ 9:00 AM Local Notifications"]
        MobileDB[("expo-sqlite WAL + busy_timeout=5000<br/>5 local tables")]
    end

    subgraph External["External Read-Only Data Sources"]
        T212["Trading 212 Public API v0 (live / demo)"]
        Yahoo["Yahoo Finance Chart & Search JSON"]
        T212CDN["Trading 212 Equities S3 CDN (Ticker Logos)"]
        GH["GitHub Releases API (Update Checks)"]
    end

    Tauri --> SPA
    SPA <-->|"HTTP /api/v1"| Axum
    SPA --> T212CDN
    Axum --> RustDB
    Axum --> Vault
    Axum --> Logger
    Scheduler --> Axum
    Axum -->|"Read-Only Allowlist"| T212
    Axum -->|"Paced 6 req/s"| Yahoo
    Axum --> GH

    RN <-->|"Sequential Queries"| MobileDB
    RN --> MServices
    MServices --> SecureStore
    WorkMgr --> MServices
    RN --> T212CDN
    MServices -->|"Direct Paced GET"| T212
    MServices -->|"Paced 6 req/s"| Yahoo
    MServices --> GH
```

### 2.1 Desktop & Web Stack (`rust/` + `frontend/`)

| Layer | Technology / File | Responsibility |
|---|---|---|
| **Binary Entry** | [rust/src/main.rs](file:///Users/sunil/Gitcode/DivYield/rust/src/main.rs) | CLI flags (`--port`, `--server-only`, `--worker-once`) and desktop Tauri launch (`port = 0` ephemeral binding) |
| **App & Router** | [rust/src/lib.rs](file:///Users/sunil/Gitcode/DivYield/rust/src/lib.rs) | Axum `/api/v1` router, embedded SPA static asset fallback ([rust/src/static_assets.rs](file:///Users/sunil/Gitcode/DivYield/rust/src/static_assets.rs)), CORS (`localhost:5173`, `127.0.0.1:5173`, `localhost:3000`, `127.0.0.1:3000`), Tauri desktop window (`1280×800`, min `900×600`, maximized), macOS `NSSavePanel` download handler with existing-file pre-removal for `WKDownload`, external link interception via `tauri-plugin-opener` |
| **Configuration** | [rust/src/config.rs](file:///Users/sunil/Gitcode/DivYield/rust/src/config.rs) | `APP_NAME = "DivYield"`, `APP_VERSION = "1.0.1"`, `DIVYIELD_DATA_DIR` override or OS data dir (`../data` in debug builds, `~/Library/Application Support/DivYield` on macOS, `%APPDATA%\DivYield` on Windows, `~/.local/share/DivYield` on Linux, `/data/data/com.divyield.app/files` if compiled for Tauri Android) |
| **SQLite Pool** | [rust/src/db.rs](file:///Users/sunil/Gitcode/DivYield/rust/src/db.rs) | `r2d2` pool (max 4 connections), `WAL` mode, `foreign_keys = ON`, schema migrations, single-row `sync_jobs` lease, key-value `settings` |
| **Providers** | [rust/src/providers/trading212.rs](file:///Users/sunil/Gitcode/DivYield/rust/src/providers/trading212.rs), [rust/src/yahoo.rs](file:///Users/sunil/Gitcode/DivYield/rust/src/yahoo.rs) | Rate-limited, retry-capable read-only HTTP clients via `reqwest` |
| **Frontend** | [frontend/src/](file:///Users/sunil/Gitcode/DivYield/frontend/src) | React 19, TypeScript, Tailwind CSS v4, Lucide icons, Recharts, `jsPDF` + `jspdf-autotable` |

### 2.2 Android Native Stack (`mobile/`)

- **Runtime**: Expo SDK `~57.0.26`, React `19.2.3`, React Native `0.86.3` (Hermes), TypeScript `~6.0.3`.
- **Direct On-Device Pipeline**: [mobile/src/services/sync.ts](file:///Users/sunil/Gitcode/DivYield/mobile/src/services/sync.ts) talks directly to Trading 212 ([mobile/src/services/trading212.ts](file:///Users/sunil/Gitcode/DivYield/mobile/src/services/trading212.ts)) and Yahoo Finance ([mobile/src/services/yfinance.ts](file:///Users/sunil/Gitcode/DivYield/mobile/src/services/yfinance.ts)), persisting into local `divyield.db` via `expo-sqlite` (`PRAGMA journal_mode = WAL; PRAGMA busy_timeout = 5000;`).
- **Concurrency Safety**: SQLite reads in `loadData()` ([mobile/App.tsx](file:///Users/sunil/Gitcode/DivYield/mobile/App.tsx)) and pre-sync metadata checks ([mobile/src/services/sync.ts](file:///Users/sunil/Gitcode/DivYield/mobile/src/services/sync.ts)) execute sequentially against the single native handle to prevent `SQLITE_BUSY` contention, with isolated error handling around derived closed positions.
- **Version Identity**: [mobile/src/services/updates.ts](file:///Users/sunil/Gitcode/DivYield/mobile/src/services/updates.ts) reads `APP_VERSION` directly from `expo.version` (`"1.0.1"`) in [mobile/app.json](file:///Users/sunil/Gitcode/DivYield/mobile/app.json) (`versionCode: 10`).

---

## 3. Security, Secrets & Diagnostics Model

### 3.1 Trading 212 Read-Only Enforcement

All Trading 212 requests pass through `Trading212Client::validate_path()` in [rust/src/providers/trading212.rs](file:///Users/sunil/Gitcode/DivYield/rust/src/providers/trading212.rs):

- **12-Path Allowlist (`READ_ALLOWLIST`)**: Only HTTP `GET` calls are ever constructed, strictly matching:
  - `/api/v0/equity/account/info`, `/api/v0/equity/account/summary`, `/api/v0/equity/account/cash`
  - `/api/v0/equity/portfolio`
  - `/api/v0/equity/metadata/instruments`, `/api/v0/equity/metadata/exchanges`
  - `/api/v0/equity/history/orders`, `/api/v0/equity/history/dividends`, `/api/v0/equity/history/transactions`
  - `/api/v0/history/orders`, `/api/v0/history/dividends`, `/api/v0/history/transactions`
- **11-Keyword Denylist (`FORBIDDEN_OPERATIONS`)**: Rejects any request path containing `buy`, `sell`, `place_order`, `execute_order`, `cancel_order`, `modify_order`, `transfer`, `deposit`, `withdraw`, `mutate`, or `delete_order`.
- **Contract Guarantee**: `rust/tests/readonly.rs` and `rust/tests/contract.rs` assert that mutating broker paths are blocked before network I/O and that no trading routes (`/api/v1/orders`, `/api/v1/trade/buy`, etc.) exist.

### 3.2 Encrypted Secrets & App Lock

- **Desktop/Web (`rust/src/secrets.rs`)**:
  - Stores secrets (`trading212_api_key`, `trading212_api_secret`, `trading212_environment`, `app_password`) inside a Fernet-encrypted JSON file (`<data_dir>/.secrets.enc`) using a random 32-byte key stored in `<data_dir>/.secret.key` (`0600` file permissions on Unix).
  - **Encryption format**: Python-compatible Fernet (`0x80 || 8-byte BE unix_secs || 16-byte IV || AES-128-CBC PKCS7 ciphertext || 32-byte HMAC-SHA256`). Decryption verifies HMAC before decrypting; no OS Keychain prompts are triggered.
  - **Masking**: API responses never return raw keys — `mask_secret()` emits `"••••••••"` (8 bullets) for length ≤ 4, or `"••••••••{last4}"` otherwise.
  - **App Password**: Stored inside `.secrets.enc` under `app_password` and verified via exact string equality after Fernet decryption (`security::verify`).
- **Android (`mobile/src/services/secureStore.ts`, `security.ts`)**:
  - Stores Trading 212 credentials, `dy_app_lock_pin` (minimum 4 digits), and `dy_app_lock_biometrics` (`'true' | 'false'`) in Android encrypted `expo-secure-store`.
  - When a PIN is set, `App.tsx` locks on launch and whenever `AppState` returns to `'active'` from `'background'` or `'inactive'`. Biometric unlock defaults to enabled when hardware + enrollment are available.

### 3.3 Toggleable Application Logs & Network Diagnostics

Controlled cleanly across [rust/src/logger.rs](file:///Users/sunil/Gitcode/DivYield/rust/src/logger.rs), [rust/src/db.rs](file:///Users/sunil/Gitcode/DivYield/rust/src/db.rs), [rust/src/routes/preferences.rs](file:///Users/sunil/Gitcode/DivYield/rust/src/routes/preferences.rs), and Settings in [frontend/src/App.tsx](file:///Users/sunil/Gitcode/DivYield/frontend/src/App.tsx):

- **Default State**: `settings.diagnostics_enabled` defaults to `"false"`.
- **Disabled Behavior**: `logger::log()` writes to `stderr` for console debugging but skips all file creation/appends; `divyield.log` is not created.
- **Enabling via Toggle Switch**: `POST /api/v1/preferences` (`{ "diagnostics_enabled": true }`) persists `"true"` in SQLite and calls `logger::set_enabled(true)`, which immediately creates parent directories, creates/opens `<data_dir>/divyield.log`, and writes `"Diagnostic logging enabled (<path>)"`.
- **Rotation & Scope**: Rotates at `5 MB` (`5 * 1024 * 1024` bytes) keeping `3` backups (`.log.1` through `.log.3`). Records API lifecycle, sync summaries, downloads, and Trading 212 / Yahoo HTTP statuses, rate limits (`429`), and network/firewall errors (never authorization headers or secrets).
- **Disabling**: `set_enabled(false)` closes the cached file handle and stops disk writes immediately.

---

## 4. Synchronization Pipeline & Caching Architecture

```mermaid
sequenceDiagram
    autonumber
    actor User
    participant Client as Web UI / Mobile App
    participant Sync as Combined Sync (combined_sync.rs / sync.ts)
    participant T212 as Trading 212 API v0
    participant Yahoo as Yahoo Finance API
    participant DB as SQLite (WAL)

    User->>Client: Click Sync Now / Auto-Sync
    Client->>Sync: Acquire In-Process Lock + DB Lease
    Sync->>T212: GET /account/cash (+ /account/summary on Desktop)
    Sync->>T212: GET /metadata/instruments (24h cached on Mobile)
    Sync->>T212: GET /portfolio
    Sync->>Sync: Derive live FX rates from local vs EUR PnL
    Sync->>DB: Upsert holdings (EUR normalized) & prune closed holdings
    Sync->>T212: Paginate /history/orders, /history/transactions, /history/dividends
    Note over Sync,T212: Mobile stops pagination once a full page is already in SQLite
    Sync->>DB: Upsert orders, cash txs, RECEIVED dividends
    Sync->>Yahoo: 8 parallel workers (167ms global gap, skip known sector/industry)
    Yahoo-->>Sync: Price, 5y dividend events, optional profile search
    Sync->>DB: Update holding yields/sectors & replace EXPECTED YFINANCE events
    Sync->>DB: Capture daily portfolio_snapshots (Desktop only) & update last_synced
    Sync-->>Client: Return summary counts & clear lock/lease
```

### 4.1 Desktop Sync Orchestration ([rust/src/services/combined_sync.rs](file:///Users/sunil/Gitcode/DivYield/rust/src/services/combined_sync.rs))

- **Concurrency Guard**: Two-tier guard using an in-process `AtomicBool` (`SyncState::running`) + `tokio::sync::Mutex<()>` plus a 600-second SQLite lease row in `sync_jobs` (`try_acquire_sync_job(&conn, source, 600)`).
- **Background Execution**: `POST /api/v1/sync` spawns `run_pipeline` via `tokio::spawn` and returns immediately (`{ "status": "started" }`). The frontend polls `GET /api/v1/sync/status` every `1,000 ms` (up to `900` attempts / 15 minutes).
- **Failure Isolation**: Trading 212 errors mark `overall_success = false`, preserve existing DB rows, skip Yahoo enrichment, and record `FAILED` in `sync_log` and `sync_jobs`. If Trading 212 succeeds with `0` holdings, orphan `EXPECTED` `YFINANCE` rows are deleted. On `overall_success`, `reporting::capture_snapshot(&conn)` snapshots active holdings into `portfolio_snapshots`.
- **Pagination & Auth Fallback (`trading212.rs`)**:
  - `test_connection` / `request` tries candidate auth headers (`Basic base64(key:secret)`, `Basic base64(key)`, raw key).
  - Paginated endpoints fetch up to `100` pages (`limit=50`) sleeping `1s` between pages, respecting `Retry-After` (clamped `[1.5s, 10s]`, up to `3` retries), and breaking gracefully if pagination hits `429`.

### 4.2 Mobile Sync Optimizations ([mobile/src/services/sync.ts](file:///Users/sunil/Gitcode/DivYield/mobile/src/services/sync.ts))

- **Lock**: Reentrant JS guard (`isSyncingActive`) + SQLite lease `settings.sync_lock_until` (`300,000 ms` / 5 min).
- **Parallel Trading 212 Fetch**: Runs `getCash`, `getPortfolio`, `getAllOrders(8)`, `getAllTransactions(8)`, `getAllDividends(100)` concurrently behind a `150 ms` start-to-start pacer, respecting `Retry-After` (`1.5s–15s`).
- **24-Hour Instruments Metadata Cache**: Reuses `t212_instruments_catalog` for `24h` (`t212_instruments_fetched_at`) when every ticker in `getPortfolio()` exists in cache, avoiding re-downloading the multi-MB instruments list on repeat syncs (preserving existing `isin` from SQLite).
- **Incremental Pagination Early-Stop**: Preloads known `transactions.external_id` and `dividend_events.external_id` (`source = 'TRADING212'`) from SQLite; stops paginating orders, cash transactions, or dividends once a non-empty page consists solely of settled records already in SQLite.
- **Yahoo Enrichment Optimizations**: `8` concurrent workers (`167 ms` global gap + shared `backoffUntil` on 429), `range=10y&interval=1mo` (smaller monthly candle payload with full 10-year dividend payout history on both Desktop and Mobile), and skips `fetchSectorIndustry` whenever SQLite `holdings` already has both `sector` and `industry`. On transient chart fetch errors (`has_chart = false`), previously cached `div_growth_*` values are preserved.

### 4.3 Schedulers

- **Desktop In-Process Scheduler ([rust/src/services/scheduler.rs](file:///Users/sunil/Gitcode/DivYield/rust/src/services/scheduler.rs))**: Sleeps `1,800 s` (30 min) per loop; when `settings.sync_frequency == "daily"` and `settings.last_synced` is missing or `≥ 24 hours` old (`24 * 3600 s`), executes `run_combined_sync(..., "AUTO")` followed by `future_investments::spawn_discovery`.
- **Windows Scheduled Task**: Updating `sync_frequency` to `"daily"` via `POST /api/v1/sync/settings` registers Windows task `DivYieldDailySync` (`schtasks /Create /TN DivYieldDailySync /SC DAILY /ST 03:00 /TR "\"<exe>\" --worker-once" /F`); `"manual"` deletes it.
- **Android WorkManager ([mobile/src/services/backgroundSync.ts](file:///Users/sunil/Gitcode/DivYield/mobile/src/services/backgroundSync.ts))**: Registers `DIVYIELD_DAILY_BACKGROUND_SYNC` (`minimumInterval: 1440` min / 24h), running `runSync()` and `runFutureInvestmentSync(100)` when enabled and credentials exist.

---

## 5. SQLite Database Schema

### 5.1 Desktop / Rust Schema ([rust/src/db.rs](file:///Users/sunil/Gitcode/DivYield/rust/src/db.rs))

| Table | Purpose | Key Columns & Uniqueness |
|---|---|---|
| `holdings` | Open/synced positions normalized to account currency | `id`, `provider`, `external_id`, `ticker`, `name`, `isin`, `currency`, `quantity`, `average_price`, `current_price`, `market_value`, `sector`, `industry`, `dividend_yield`, `annual_dividend`, `payout_frequency`, `div_growth_1y`, `div_growth_5y`, `div_growth_history` (JSON), `fx_rate`, `updated_at`; `UNIQUE(provider, external_id)` |
| `transactions` | Filled orders, deposits, withdrawals, interest, manual & CSV entries | `id`, `date`, `ticker` (nullable), `type`, `quantity`, `price`, `amount`, `fees`, `currency`, `external_id`, `source`, `notes`, `synced_at`; `UNIQUE(external_id)` |
| `dividend_events` | Received payouts (`TRADING212` / `MANUAL` / `CSV`) & projected payouts (`YFINANCE`) | `id`, `ticker`, `declaration_date`, `ex_dividend_date`, `record_date`, `payment_date`, `amount`, `currency`, `source`, `status` (`RECEIVED`/`EXPECTED`), `external_id`, `updated_at`; `UNIQUE(source, external_id)` |
| `portfolio_snapshots` | Daily EOD position snapshots captured on syncs for exact reports | `id`, `snap_date` (`YYYY-MM-DD` UTC), `ticker`, `name`, `quantity`, `price`, `market_value`, `sector`, `currency`; `UNIQUE(snap_date, ticker)` |
| `cash_interest` | Manual & estimated uninvested cash interest periods | `id`, `period_start`, `period_end`, `average_balance`, `annual_rate`, `interest_earned`, `source`, `notes`, `created_at`; `UNIQUE(source, period_start, period_end)` |
| `instrument_mappings` | Custom overrides mapping T212 ticker -> Yahoo symbol | `id`, `trading212_ticker UNIQUE`, `yahoo_ticker`, `confidence` (`AUTO`/`MANUAL`), `updated_at` |
| `sync_jobs` | Cross-connection sync lease table | `id`, `source`, `status` (`RUNNING`/`COMPLETED`/`FAILED`), `lease_expires_at`, `error_message`, `created_at`, `updated_at` |
| `sync_log` | Sync run audit records | `id`, `provider`, `entity_type`, `external_id`, `status`, `items_synced`, `error_message`, `synced_at`; `UNIQUE(provider, entity_type, external_id)` |
| `settings` | Preferences, cached balances, discovery JSON & flags | `key PRIMARY KEY`, `value`. Defaults: `base_currency="EUR"`, `tax_jurisdiction="NL"`, `sync_frequency="manual"`, `diagnostics_enabled="false"` |

### 5.2 Mobile Schema Differences ([mobile/src/services/database.ts](file:///Users/sunil/Gitcode/DivYield/mobile/src/services/database.ts))

Mobile uses 5 local tables (`holdings`, `transactions`, `dividend_events`, `settings`, `sync_log`):
- `holdings` includes `ppl REAL DEFAULT 0` (unrealized broker P&L stored directly on the row for `getPortfolioSummary()`) as well as `div_growth_1y`, `div_growth_5y`, and `div_growth_history` (migrated safely on startup via `PRAGMA table_info(holdings)`).
- `transactions` names its cash total column `total_amount` (instead of `amount`).
- `cash_interest`, `instrument_mappings`, `sync_jobs`, and `portfolio_snapshots` are omitted on Android (sync locking uses `settings.sync_lock_until`, and `ReportsView` computes from live holdings/transactions/dividends).

---

## 6. Financial Calculations & Algorithms

Every calculation below documents the exact formulas and thresholds implemented in the codebase.

### 6.1 Rounding & Numeric Formatting ([rust/src/round.rs](file:///Users/sunil/Gitcode/DivYield/rust/src/round.rs))

- **`round(x, digits)`**: Formats `f64` to `digits` decimals (`"{:.*}"`) and reparses to `f64`, producing IEEE-754 **half-to-even** rounding matching Python's `round()` (e.g., `r2(2.675) == 2.67`, `r2(0.375) == 0.38`). Shorthands: `r1(x)` (1 decimal), `r2(x)` (2 decimals), `r4(x)` (4 decimals). Non-finite values pass through unchanged.
- **`round_int(x)`**: Half-to-even integer rounding (`floor + 1` when `frac > 0.5` or `frac == 0.5` and `floor` is odd).
- **Mobile**: Uses `Math.round(v * 100) / 100` for 2 decimals (`10000` for 4 decimals).

### 6.2 FX Rate Derivation & Portfolio Valuation

Implemented in `derive_fx_rates` ([rust/src/services/t212_sync.rs](file:///Users/sunil/Gitcode/DivYield/rust/src/services/t212_sync.rs#L65-L118) and [mobile/src/services/sync.ts](file:///Users/sunil/Gitcode/DivYield/mobile/src/services/sync.ts#L222-L249)):

1. **Account Currency Resolution (Desktop)**: Checks `GET /equity/account/summary` currency -> falls back to `/equity/account/cash` -> falls back to `settings.base_currency` -> `"EUR"`. (Mobile reads `cash.currency || "EUR"`.)
2. **Live FX Derivation to Account Currency**: For every open position whose instrument currency `curr != account_currency`:
   - `local_pnl = (currentPrice - averagePrice) * quantity`
   - `eur_pnl = ppl - COALESCE(fxPpl, 0.0)` *(pure equity gain in EUR excluding FX movement)*
   - Sum per currency across positions. On Desktop, if `|local_totals[curr]| > 0.01`, `rate[curr] = eur_totals[curr] / local_totals[curr]`. On Mobile, `|local_pnl| > 0.01` per position, and `|totals.localPnl| > 1.0` with sanity guard `0.0001 < rate < 100.0`.
   - **GBP/GBX Pairing**: If `GBP` is derived without `GBX`, `GBX = GBP / 100.0`; if `GBX` is derived without `GBP`, `GBP = GBX * 100.0`.
   - **Default Fallbacks**: `EUR = 1.0`, `USD = 0.90`, `GBP = 1.17`, `GBX = 0.0117`.
3. **Normalized Holding Fields (per position)**:
   - `market_value = quantity * currentPrice * fx_rate` *(Desktop falls back to `quantity * avgPrice * fx_rate + ppl` if `currentPrice <= 0`)*
   - `invested_eur = market_value - ppl`
   - `average_price = invested_eur / quantity` (when `quantity > 0`)
   - `current_price = currentPrice * fx_rate`
4. **Portfolio Summary (`GET /api/v1/portfolio` & `getPortfolioSummary`)**:
   - `holdings_value = SUM(market_value)` across `quantity > 0`
   - `total_invested = SUM(quantity * average_price)` across `quantity > 0`
   - `unrealized_pnl = holdings_value - total_invested` *(Mobile sums stored `SUM(ppl)`)*
   - `unrealized_pnl_percent = (unrealized_pnl / total_invested) * 100` (or `0` when `total_invested == 0`)
   - **`total_value = total_cash > 0 ? total_cash : holdings_value + free_cash`** — uses Trading 212's authoritative `cash.total` (cash + investments) when positive, matching the broker app directly.

### 6.3 Ticker Resolution, Yield Normalization & Dividend Projection

#### Yahoo Ticker Mapping (`resolve_yahoo_symbol` / `mapT212ToYahoo`)
Applied in priority order ([rust/src/services/yahoo_sync.rs](file:///Users/sunil/Gitcode/DivYield/rust/src/services/yahoo_sync.rs#L40-L116)):
1. `"FB"` → `"META"` (`mobile` also maps `"GOOG"` → `"GOOGL"`).
2. *(Desktop only)* User override in SQLite `instrument_mappings` (matching full `external_id` or base prefix before `_`).
3. Existing dot suffix (`ASML.AS`) preserved unchanged.
4. Trading 212 underscore country code (`TICKER_CC_EQ`): `US` → `TICKER`, `NL` → `TICKER.AS`, `GB`/`UK` → `TICKER.L`, `DE` → `TICKER.DE`, `FR` → `TICKER.PA`, `BE` → `TICKER.BR`, `IT` → `TICKER.MI`, `ES` → `TICKER.MC`, `CH` → `TICKER.SW`, unknown → bare `TICKER`.
5. Lowercase trailing exchange character (e.g. `ASMLa` → `ASML.AS`, `d` → `.DE`, `l` → `.L`, `p` → `.PA`, `e` → `.MC`).
6. Default: strip `_...` and uppercase.

#### Yield & Annual Dividend Formulas
- **Desktop ([rust/src/services/yahoo_sync.rs](file:///Users/sunil/Gitcode/DivYield/rust/src/services/yahoo_sync.rs))**:
  - Account-currency conversion helper: `to_account(amt) = amt * (holding.current_price / yahoo_price)` when both prices `> 0`, else `amt * holding.fx_rate`.
  - Trailing 12-month dividends per share: `raw_annual_per_share = SUM(amount)` for events with `date >= today - 365 days`.
  - **Pence / Unit Mismatch Normalization (`normalize_annual_per_share`)**: When `yahoo_price > 0 && raw_annual_per_share / yahoo_price > 0.5`, divides `annual_per_share` by `100.0` *before* computing both `dividend_yield = r2((annual_per_share / yahoo_price) * 100)` and `annual_dividend = r2(to_account(annual_per_share) * holding.quantity)` (preventing 100× GBX/GBP distortion in forward income and portfolio growth weights).
- **Mobile ([mobile/src/services/yfinance.ts](file:///Users/sunil/Gitcode/DivYield/mobile/src/services/yfinance.ts))**:
  - Rejects any ticker whose latest dividend is older than `460 days` (`"None"`, yield `0`, annual `0`, projections `[]`).
  - `annualDividend (per share) = lastAmount * paymentsPerYear` (`12` Monthly, `4` Quarterly, `2` Semi-Annual, `1` Annual), applying the same `/ 100` pence normalization whenever `annualDividend / regularMarketPrice > 0.5` (and to `projectedPerShare` when `lastAmount / regularMarketPrice > 0.5`).
  - `dividend_yield = round((annualDividend / regularMarketPrice) * 100, 2)`.
  - `annual_dividend (holding total EUR) = round(annualDividend * holding.quantity * holding.fx_rate, 2)`.

#### Frequency Inference & Forward Date Projection
- **Payout Frequency**:
  - **Desktop**: Uses average gap across the last 4 dividend dates (`(last - d[len-4]) / 3.0`, or gap between last 2 if fewer than 4; defaults to `QUARTERLY` if `< 2` events):
    - `< 45d` → `MONTHLY` (step `30` days)
    - `< 120d` → `QUARTERLY` (step `91` days)
    - `< 240d` → `SEMI_ANNUAL` (step `182` days)
    - `≥ 240d` → `ANNUAL` (step `365` days)
  - **Mobile**: Averages all inter-dividend gaps `> 10` days across history (`<= 45` Monthly, `<= 120` Quarterly, `<= 240` Semi-Annual, `> 240` Annual).
- **Forward Projection**:
  - Starting from `next_d = last_date + step`, advances by `step` until `>= today` (`> now` on mobile), then collects dates through `today + 365 days`.
  - Desktop enforces a `> 20`-day minimum spacing between projected dates and normalizes pence (`if yahoo_price > 0 && last_amt / yahoo_price > 0.5 { last_amt /= 100.0 }`), storing `total_holding_payout = r2(to_account(last_amt) * quantity)` as `status = 'EXPECTED'`, `source = 'YFINANCE'`.
  - Mobile computes `projectedTotal = round(lastAmount * shares, 2)` and multiplies by `fx_rate` before storing `status = 'EXPECTED'`, `currency = 'EUR'`.

### 6.4 Derived Closed Positions

Calculated dynamically by SQL CTE `agg` over `transactions WHERE type IN ('BUY', 'SELL') AND ticker IS NOT NULL AND ticker != ''` grouped by `ticker` ([rust/src/routes/portfolio.rs](file:///Users/sunil/Gitcode/DivYield/rust/src/routes/portfolio.rs#L36-L120) and [mobile/src/services/database.ts](file:///Users/sunil/Gitcode/DivYield/mobile/src/services/database.ts#L225-L280)):

- Qualifying filter: `bought > 0 AND sold >= bought`, ordered by `MAX(date WHERE type='SELL') DESC`.
- `shares = bought - sold`
- `cost_basis = SUM(BUY quantity * price)`
- `average_buy_price = cost_basis / bought`
- `unknown_prices = COUNT(SELL rows where price IS NULL OR price = 0)`:
  - If `unknown_prices > 0`: `average_sell_price = null`, `realized_pnl = null`, `realized_pnl_percent = null` (missing data is never guessed).
  - Otherwise: `average_sell_price = sell_value / sold`, `realized_pnl = sell_value - cost_basis`, `realized_pnl_percent = (realized_pnl / cost_basis) * 100` when `cost_basis > 0`.

### 6.5 Portfolio Analytics & Diversification Scoring

Implemented in [rust/src/routes/analytics.rs](file:///Users/sunil/Gitcode/DivYield/rust/src/routes/analytics.rs):

#### Core Metrics (`overview`)
- If `annual_dividend <= 0 && dividend_yield > 0`: `annual_dividend = market_value * (dividend_yield / 100.0)`.
- Empty sector defaults to `"Unclassified"` in Rust (`"Other"` in Desktop Dashboard `AllocationChart` and Mobile Dashboard Donut; `"Unassigned / ETFs"` in Mobile `AnalyticsView`); empty frequency defaults to `"Quarterly"`.
- `portfolio_yield = (total_annual_dividend / total_value) * 100`
- `yield_on_cost = (total_annual_dividend / total_invested) * 100`
- Concentration warnings:
  - **Single-stock**: `holding_pct > 15.0%`
  - **Sector**: `sector_pct > 25.0%`
- **Top-N Weights**: `top1`, `top3`, `top5`, `top10` = sum of largest `N` holdings' portfolio percentages.

#### Desktop Diversification Engine (`/api/v1/analytics/diversification`)
- **Herfindahl-Hirschman Index (HHI)**: `HHI = Σ (w_i)^2` where `w_i` is each holding's percentage weight (`0–100` scale; rounded `r1`, theoretical range `0` to `10,000`).
- **Effective Holdings**: `effective_holdings = r1(10,000 / HHI)` (if `HHI > 0`).
- **Weighted Overall Score (0–100)** using `round_int(0.35 * s_hhi + 0.30 * s_sec + 0.20 * s_inc + 0.15 * s_cnt)`:
  1. **Holding Balance (`s_hhi`, 35%)**:
     - `HHI ≤ 800`: `100` (`excellent`)
     - `800 < HHI ≤ 1500`: `trunc(100 - (HHI - 800) * (20 / 700))` (`good`)
     - `1500 < HHI ≤ 2500`: `trunc(80 - (HHI - 1500) * (30 / 1000))` (`moderate`)
     - `HHI > 2500`: `max(10, trunc(50 - (HHI - 2500) * (40 / 7500)))` (`poor`)
  2. **Sector Spread (`s_sec`, 30%)**:
     - `s_sec = clamp(trunc(min(sector_count * 12.5, 100) - max(0, max_sector_pct - 25) * 1.5), 10, 100)`
     - Status: `≥ 85` `excellent`, `≥ 70` `good`, `≥ 50` `moderate`, `< 50` `poor`.
  3. **Dividend Income Balance (`s_inc`, 20%)**:
     - If `total_div <= 0`: `75` (`good`).
     - Else let `top3_inc` = sum of top 3 holdings' `% of total annual dividend income`:
       - `≤ 30%`: `100` (`excellent`)
       - `30% < top3_inc ≤ 50%`: `trunc(100 - (top3_inc - 30))` (`good`)
       - `50% < top3_inc ≤ 70%`: `trunc(80 - (top3_inc - 50) * 1.25)` (`moderate`)
       - `> 70%`: `max(10, trunc(55 - (top3_inc - 70) * 1.5))` (`poor`)
  4. **Asset Count Adequacy (`s_cnt`, 15%)**:
     - `≥ 25`: `100` (`excellent`)
     - `15..24`: `min(99, trunc(80 + (count - 15) * 2))` (`good`)
     - `8..14`: `min(79, trunc(55 + (count - 8) * 3.5))` (`moderate`)
     - `< 8`: `max(15, count * 6)` (`poor`)
- **Ratings**: `≥ 85` `"Highly Diversified"`, `≥ 70` `"Well Diversified"`, `≥ 50` `"Moderately Concentrated"`, `< 50` `"High Risk / Concentrated"`.
- **Income Concentration Risk (Top 10 Income Payers)**:
  - `"high"` if `income_pct > 20.0%` or `(income_pct - capital_pct) > 12.0%`
  - `"moderate"` if `income_pct > 10.0%` or `(income_pct - capital_pct) > 6.0%`
  - `"balanced"` otherwise.
- **Mobile Score Formula (`mobile/src/components/analytics/AnalyticsView.tsx`)**:
  Uses the simplified heuristic `min(100, round(min(40, holdings.length * 2) + max(0, 60 - (hhi / 3000) * 60)))` and derives `effectiveHoldings` if needed from `10000 / hhi`.

#### Country / Geographic Classification Heuristic
Shared by Desktop (`reporting::region_for_ticker`, `analytics.rs`) and Mobile (`AnalyticsView.tsx`, `ReportsView.tsx`) using uppercased ticker suffix/shape:
- **United States**: ends with `_US_EQ`, contains `.US`, or (`!`contains `_` or `.`, length `≤ 5`, does not end with `L`, `D`, or `A`)
- **Netherlands & Euronext**: ends with `_NL_EQ`, contains `.AS`, or ends with `A`
- **United Kingdom**: ends with `_GB_EQ`, contains `.L`, or ends with `L`
- **Germany & DAX**: ends with `_DE_EQ`, contains `.DE` or `.XETRA`, or ends with `D`
- **International / Other**: everything else

#### Dividend Growth (12M, 5Y CAGR, Year-on-Year & Assets Breakdown)

Implemented across [rust/src/services/yahoo_sync.rs](file:///Users/sunil/Gitcode/DivYield/rust/src/services/yahoo_sync.rs), [rust/src/routes/analytics.rs](file:///Users/sunil/Gitcode/DivYield/rust/src/routes/analytics.rs) (`/api/v1/analytics/growth`), [mobile/src/services/yfinance.ts](file:///Users/sunil/Gitcode/DivYield/mobile/src/services/yfinance.ts), and [mobile DividendGrowthSection.tsx](file:///Users/sunil/Gitcode/DivYield/mobile/src/components/analytics/DividendGrowthSection.tsx):

- **Per-Asset Trailing 12M Windows & Partial-Year Guard (`compute_dividend_growth` / `computeDividendGrowthMetrics`)**:
  - Rejects stale payers whose latest payout is older than `460` days.
  - Partitions split-adjusted Yahoo `events.dividends` into 6 exact calendar-year-back windows `W_0..W_5` where window `k` sums payouts with `shift_years_back(today, k + 1) < date <= shift_years_back(today, k)`.
  - Infers minimum expected payouts per complete 12-month window (`min_count`: `9` Monthly, `3` Quarterly, `2` Semi-Annual, `1` Annual). Incomplete launch/partial years (`counts[k] < min_count`) stay `null` instead of producing artificial first-year YoY spikes.
  - `div_growth_1y = r2((W_0 - W_1) / W_1 * 100)` when both `W_0` and `W_1` are complete.
  - `div_growth_5y = r2(((W_0 / W_5)^(1 / 5) - 1) * 100)` when both `W_0` and `W_5` are complete (5-year annualized CAGR per year).
  - Stores all 5 trailing YoY intervals (`years_ago = 0..4`, `period_start`, `period_end`, `per_share`, `growth_percent`) as JSON in `holdings.div_growth_history`.
- **Portfolio-Wide Income-Weighted Aggregation**:
  - Uses weight `w_i = annual_dividend` if `> 0`, else `market_value` (with unweighted mean fallback if all qualifying weights equal `0`).
  - Computes `dividend_growth_1y_percent` (Last 12 months YoY), `dividend_growth_5y_percent` (Last 5 years CAGR per year), and `yearly_per_share_growth` across each trailing 12-month interval (`Last 12M`, `1–2Y Ago`, `2–3Y Ago`, `3–4Y Ago`, `4–5Y Ago`, rendered with ending year `YYYY · period (% YoY)`).
- **Assets Breakdown Donut Buckets (`assets_breakdown_5y` & `assets_breakdown_1y`)**:
  - Groups qualifying holdings into 5 annual growth tiers (`>11%/year`, `8-11%/year`, `5-8%/year`, `3-5%/year`, `<3%/year`), omitting empty buckets and sorting assets within each bucket by `growth_percent DESC`.
- **Realized Calendar-Year Cash Flows & CAGR (`years`, `cagr_percent`)**:
  - Sums `dividend_events WHERE status = 'RECEIVED'` grouped by calendar year (`YYYY`).
  - **YoY Growth %**: `r2((amount[y] - amount[y-1]) / amount[y-1] * 100)` when `amount[y-1] > 0`.
  - **CAGR %**: Given `n = years.len() - 1 ≥ 1`, `first > 0`, `last > 0`: `r2(((last / first)^(1 / n) - 1) * 100)`.

### 6.6 Compounding Forward Dividend Simulator

Implemented identically on Desktop (`/api/v1/analytics/projections`, [analytics.rs#L559-L637](file:///Users/sunil/Gitcode/DivYield/rust/src/routes/analytics.rs#L559-L637)) and Mobile (`AnalyticsView.tsx`):
- **Defaults**:
  - Desktop: `years = 10` (`1..=30`), `dividend_growth_rate = 5.0%` (`0..=50`), `expected_price_growth = 3.0%` (`-20..=30`), `dividend_reinvestment = true`, `annual_contribution = 0.0`. (Zero portfolio fallback: `curr_value = 10,000`, `curr_dividend = 350`).
  - Mobile: `projYears = 10` (`3,5,10,15,20`), `dividendGrowthRate = 6.0%`, `expectedPriceGrowth = 4.0%`, `reinvestDividends = true`, `annualContribution = 1000`. (Zero annual dividend fallback: `totalValue * 0.035`).
- **Annual Iteration Loop** (`yr = 1..=years`):
  1. `ann_div = ann_div * (1 + dividend_growth_rate / 100)`
  2. `cumulative_dividends = cumulative_dividends + ann_div`
  3. `port_val = port_val * (1 + expected_price_growth / 100)`
  4. If `dividend_reinvestment == true`:
     - `port_val = port_val + ann_div`
     - `reinvest_yield = port_val > 0 ? (ann_div / port_val) : 0.035`
     - `ann_div = ann_div + ann_div * reinvest_yield`
  5. If `annual_contribution > 0`:
     - `port_val = port_val + annual_contribution`
     - `contrib_yield = port_val > 0 ? (ann_div / port_val) : 0.035`
     - `ann_div = ann_div + annual_contribution * contrib_yield`
     - `invested = invested + annual_contribution`
  6. `yield_on_cost = invested > 0 ? (ann_div / invested) * 100 : 0`
  7. `monthly_dividend = ann_div / 12`

### 6.7 Income Planner & New Stock Discovery

Implemented in [rust/src/routes/analytics.rs#L1104-L1353](file:///Users/sunil/Gitcode/DivYield/rust/src/routes/analytics.rs#L1104-L1353), [rust/src/services/future_investments.rs](file:///Users/sunil/Gitcode/DivYield/rust/src/services/future_investments.rs), [mobile/src/services/database.ts#L656-L917](file:///Users/sunil/Gitcode/DivYield/mobile/src/services/database.ts#L656-L917), and [mobile/src/services/futureInvestments.ts](file:///Users/sunil/Gitcode/DivYield/mobile/src/services/futureInvestments.ts):

1. **12-Month Window & Gap Detection**:
   - Builds 12 consecutive calendar months starting at the current month (`[YYYY-MM_0 .. YYYY-MM_11]`).
   - Aggregates all `dividend_events` (`RECEIVED` + `EXPECTED`) per month and distinct day-of-month `paid_days`.
   - `total_annual_income = Σ(monthly total)`, `monthly_average = round(total_annual_income / 12, 2)`.
   - Month `m` is a **gap month** iff `total_annual_income > 0 && month_total < monthly_average`, with `gap_amount = monthly_average - month_total`.
2. **Distribution Stability Badge (Desktop UI)**: `0–2` gap months → `High`, `3–5` → `Moderate`, `6+` → `Lumpy`.
3. **Existing Holding Recommendations**:
   - Eligible if the holding is already scheduled in month `m`, paid historically in month number `1..=12`, or `payout_frequency == "MONTHLY"`.
   - `payout_per_share = (annual_dividend / quantity) / freq_divisor` (Mobile falls back across actual month total `/ quantity` -> `annual_dividend` -> `current_price * yield%`), where `freq_divisor` is `12` (`MONTHLY`), `4` (`QUARTERLY`/default), `2` (`SEMI_ANNUAL`), `1` (`ANNUAL`).
   - `shares_to_fill_gap = ceil(gap_amount / payout_per_share)` (if `gap_amount > 0`), `capital_needed = shares_to_fill_gap * current_price`.
   - Desktop ranks top 5 by highest `dividend_yield` (ties broken by lowest `capital_needed`). Mobile scores by `(dividend_yield * 100) - (capital_needed * 0.001)` in gap months (all matching holdings returned).
4. **Missing-Day Candidate Discovery & Matching**:
   - **Discovery Sync (`maxBatch = 100`)**: Fetches Trading 212 `STOCK`/`ETF` catalog, skips owned tickers and already-validated tickers, queries Yahoo Finance `chart` (`8` workers Desktop / `5` Mobile), rejects tickers with price `≤ 0`, no dividends, or latest payout older than `460 days` (`MAX_DIVIDEND_AGE_DAYS = 460` zombie filter), derives `typical_days` & `payout_months` from up to the last `8` payouts, filters `UFI`/`UNIFI`, and stores results in `settings.future_investment_candidates` (Mobile also bundles `29` fallback `STARTER_CANDIDATES` before first discovery).
   - **Missing-Day Assignment (up to `30` days/month)**: Scans empty calendar days `1..=days_in_month` not in `paid_days`. Selects unassigned unowned candidates matching `frequency == "monthly" || payout_months.contains(month)`, matching **exact** `typical_days` first and falling back to **±2 days** (`|typical_day - day| <= 2`), max 1 assigned day per candidate per month.

### 6.8 Reporting Engine: Snapshots, Replay, MoM/YoY & Calendar Matrix

#### Period & Portfolio Resolution ([rust/src/services/reporting.rs](file:///Users/sunil/Gitcode/DivYield/rust/src/services/reporting.rs))
- **Available Completed Periods (`GET /api/v1/reports/periods`)**: Scans `MIN(date)`, `MIN(payment_date)`, `MIN(period_end)` across `transactions`, `dividend_events`, `cash_interest` and emits months/years up through `last_completed` (1st of previous calendar month, max 600 months).
- **Period Bounds**: Monthly `[YYYY-MM-01, next_month_01)`, `period_end = last_day_of_month`; Yearly `[YYYY-01-01, YYYY+1-01-01)`, `period_end = YYYY-12-31`.
- **Two-Path Period-End Holdings Valuation**:
  1. **Exact Snapshot Path (`coverage = "exact"`)**: Uses rows from `portfolio_snapshots` at `MAX(snap_date) <= period_end`.
  2. **Transaction Replay Path (`coverage = "approximate"`)**: If no snapshot exists on or before `period_end`, nets `BUY` (`+quantity`) and `SELL` (`-quantity`) across `transactions WHERE date < end_exclusive`. Any ticker with net `quantity > 0` uses a 3-step price waterfall:
     1. Latest `BUY`/`SELL` `price > 0` for that ticker with `date < end_exclusive`
     2. `holdings.current_price` if `> 0`
     3. `holdings.average_price` (else `0.0`)
  - **Missing History Flag (`coverage = "partial"`)**: Any currently active holding (`quantity > 0`) absent from the replayed positions is recorded in `missing_history`.
- **Summary Buckets (`summary`)**: Sums period transactions into `deposits` (`DEPOSIT`), `withdrawals` (`WITHDRAW`), `buys` (`BUY`), `sells` (`SELL`), `interest_received` (`INTEREST_ON_FREE_CASH`, `LENDING_INTEREST`), `fees` (`FEE` + per-row `fees`), and `dividends_received` from `dividend_events WHERE status = 'RECEIVED'`.

#### Month-on-Month, YoY & Matrix Metrics ([frontend/src/lib/reportPdf.ts](file:///Users/sunil/Gitcode/DivYield/frontend/src/lib/reportPdf.ts) & [mobile ReportsView.tsx](file:///Users/sunil/Gitcode/DivYield/mobile/src/components/reports/ReportsView.tsx))
- **Monthly Stream**: Resolves `received` (`status == 'RECEIVED'`) and `expected` (`status == 'EXPECTED'`) per month `1..12` for `reportYear`. In **Monthly** mode, both UI charts and PDF/MoM tables filter strictly to the selected month; in **Yearly** mode, all 12 months plus totals render.
- **Month-on-Month (`MoM`) & Year-over-Year (`YoY`)**:
  - Desktop `reportPdf.ts`: `total = received + expected`. January (`idx = 0`) compares against December of `reportYear - 1` (`prevYearHistory.months[11].total`); other months compare against `streamPoints[idx - 1].total`. `YoY` compares `total` against the same month of `reportYear - 1` (`prev <= 0` renders `"-"`).
  - Mobile `ReportsView.tsx`: Sets January `MoM` to `"—"`, outputs `"New"` when `prev <= 0 && curr > 0`, and compares `received` (excluding forecast) for `YoY`.
- **Dividend Calendar Matrix**: Aggregates `received + expected` per year and month (`Jan..Dec`, integer rounded in table cells) and lists prior-year payout summaries and chronological prior-year payouts (`< reportYear`).

### 6.9 Netherlands Box 3 Wealth Tax Estimator ([rust/src/routes/tax.rs](file:///Users/sunil/Gitcode/DivYield/rust/src/routes/tax.rs))

#### Versioned Rules (`RULES`)

| Tax Year | Cash Deemed Return | Investments Deemed Return | Single Allowance | Fiscal Partner Allowance | Box 3 Tax Rate | Rule Status |
|---|---|---|---|---|---|---|
| **2024** | `1.03%` | `6.04%` | `€57,000.00` | `€114,000.00` | `36.0%` | `Final` |
| **2025** *(default)* | `1.44%` | `5.88%` | `€57,684.00` | `€115,368.00` | `36.0%` | `Provisional` |
| **2026** *(+2027–2030 fallback)* | `1.50%` | `5.95%` | `€57,684.00` | `€115,368.00` | `36.0%` | `Estimate` |

#### Exact Calculation Steps
1. **Inputs**:
   - Portfolio mode: `investments = COALESCE(SUM(holdings.market_value), 0)`, `cash = COALESCE(settings.account_free_cash, 0)`, `received_dividends = COALESCE(SUM(dividend_events.amount WHERE status='RECEIVED' AND year), 0)`.
   - Override mode (`investments_override` or `cash_override`): uses supplied value(s) (`0.0` for omitted field), with `received_dividends = 0.0` and `withholding_tax_credit = 0.0`.
2. **Threshold Check**: `total_assets = investments + cash`; `allowance = has_fiscal_partner ? threshold_partner : threshold_single`. If `total_assets <= allowance`, all deemed returns, taxable wealth, gross liability, credit, and net liability return `0.0` with `is_below_threshold = true`.
3. **Above Threshold (`total_assets > allowance`)**:
   - `deemed_inv = investments * (investments_rate / 100)`
   - `deemed_cash = cash * (savings_rate / 100)`
   - `total_deemed = deemed_inv + deemed_cash`
   - `effective_rate = total_deemed / total_assets` *(returned as `effective_return_rate = r2(effective_rate * 100)`)*
   - `taxable_wealth = total_assets - allowance`
   - `taxable_benefit = taxable_wealth * effective_rate`
   - `gross_liability = taxable_benefit * (tax_rate / 100)`
   - `withholding_tax_credit = r2(received_dividends * 0.15)` *(flat 15% credit in portfolio mode)*
   - `estimated_net_liability = r2(max(r2(gross_liability) - withholding_tax_credit, 0.0))`

### 6.10 Uninvested Cash Interest Estimator & CSV Tools ([rust/src/routes/data_tools.rs](file:///Users/sunil/Gitcode/DivYield/rust/src/routes/data_tools.rs), [rust/src/csv_data.rs](file:///Users/sunil/Gitcode/DivYield/rust/src/csv_data.rs))

- **Cash Interest Estimator (`POST /api/v1/data-tools/cash-interest/estimate`)**:
  - `days = (period_end - period_start) + 1` (inclusive calendar days; defaults `period_start` to 1st of current month and `period_end` to today).
  - `interest_earned = round(average_balance * (annual_rate_percent / 100.0) * (days / 365.0), 4)`
  - `daily_accrual = round(interest_earned / days, 6)`
  - Stored upserted on `UNIQUE(source, period_start, period_end)`. `total_interest_ytd` sums current-year `cash_interest.interest_earned` plus `transactions.amount` where `type = 'INTEREST'`.
- **CSV Import (`POST /api/v1/data-tools/import.csv?dataset=...`)**:
  - `holdings`: upserts with `provider='CSV_IMPORT'`, `external_id="CSV_H_{idx}_{ticker}"`.
  - `transactions`: `INSERT OR IGNORE` with `source='CSV_IMPORT'`, `external_id="CSV_TX_{idx}_{date}_{type}"` (`BUY`/`SELL`/`DIVIDEND`/`CASH`/`INTEREST`).
  - `dividends`: `INSERT OR IGNORE` with `source='CSV_IMPORT'`, `external_id="CSV_DIV_{idx}_{ticker}_{payment_date}"`.
- **Exports**:
  - Backend CSV endpoints emit RFC/Excel CRLF CSVs (`transactions`, `dividends`, `holdings`, and `yahoo` Yahoo Finance portfolio format `Symbol,Current Price,Date,Time,Change,Open,High,Low,Volume,Trade Date,Purchase Price,Quantity,Commission,High Limit,Low Limit,Comment`).
  - Desktop Statements export UTF-8 BOM cash-flow CSV (`divyield-report-<period>.csv`) and multi-page branded A4 PDF (`divyield-report-<period>.pdf` using `jsPDF` + `jspdf-autotable` with `2x` SVG→PNG chart captures and version/GitHub footer). Desktop WebView stages client-generated files via `POST /api/v1/export/stage` -> one-time `GET /api/v1/export/stage/{id}` attachment download to trigger macOS `NSSavePanel`.

---

## 7. Complete REST API v1 Reference (`rust/`)

All routes live under `/api/v1` and read exclusively from SQLite or encrypted local stores (except `/updates`, `/credentials/trading212/test`, `/sync`, `/enrich`, and `/instruments/discover`):

| Group | Method & Path | Purpose / Key Parameters |
|---|---|---|
| **Health & Prefs** | `GET /health` | DB health, `APP_VERSION`, UTC microsecond timestamp, `log_path`, `diagnostics_enabled`, `log_exists` |
| | `GET /updates` | GitHub releases/tags check (`?force=true`, 1h cache) |
| | `GET /preferences`, `POST /preferences` | Base currency (`EUR`/`USD`/`GBP`), `account_currency`, `diagnostics_enabled`, `log_path`, `log_exists` |
| | `POST /system/factory-reset` | Clears DB (`holdings`, `transactions`, `dividend_events`, `cash_interest`, `sync_log`, `instrument_mappings`, `sync_jobs`, `settings`; optionally clears T212 credentials; preserves `app_password` & `portfolio_snapshots`) |
| **Security & Auth** | `GET /security/status` | `{ is_password_set }` |
| | `POST /security/verify`, `/set`, `/remove` | Verify/set/remove local app password (`400` on wrong current password, `422` on empty required fields) |
| | `GET /connections` | Masked Trading 212 connection status (`eodhd` field is always `null`; EODHD is retired and unused) |
| | `POST/DELETE /credentials/trading212`, `POST .../test` | Save, delete, or live-verify T212 credentials (`live` \| `demo`) |
| **Sync** | `POST /sync`, `GET /sync/status` | Start background combined sync; poll current step (`1..8`) & last result (`eodhd_*` fields are legacy `null` placeholders) |
| | `GET/POST /sync/settings` | Get/update `sync_frequency` (`manual` \| `daily`) + Windows scheduler |
| **Portfolio** | `GET /portfolio`, `GET /holdings`, `GET /holdings/closed` | Account summary, open holdings (`quantity > 0`), derived closed positions |
| | `GET /transactions` | Paginated history (`limit=1..200` default 50, `offset>=0`, `ticker`, `type`) |
| **Dividends** | `GET /dividends`, `GET /dividends/expected` | Received T212 payouts vs projected YFinance payouts |
| | `GET /calendar` | Merged calendar filtered by `year`, `month`, `from_date`, `to_date`, `ticker`, `status` (`RECEIVED`/`EXPECTED`) |
| **Mappings** | `GET/POST /mappings`, `DELETE /mappings/{id}`, `POST /enrich` | Custom Trading 212 -> Yahoo ticker overrides & on-demand Yahoo enrichment |
| **Analytics** | `GET /analytics/overview`, `/allocation`, `/dividends`, `/value` | Portfolio totals, sector breakdown, yield/YOC, concentration warnings, frequency split |
| | `GET /analytics/projections` | Compounding simulator (`years`, `dividend_growth_rate`, `dividend_reinvestment`, `annual_contribution`, `expected_price_growth`) |
| | `GET /analytics/growth`, `/diversification`, `/income-planner` | 1Y/5Y dividend growth KPIs, Assets Breakdown buckets, 5Y YoY intervals & realized calendar-year CAGR/YoY; 4-pillar diversification score/HHI/regions; 12m gap & missing-day planner |
| **Reports** | `GET /reports/periods`, `/reports/{year}`, `/reports/{year}/{month}` | Completed period list, annual/monthly snapshot/replay statements (`404` for future periods, `400` for out-of-range year/month) |
| **Discovery** | `POST /instruments/discover`, `GET .../status`, `GET /instruments/candidates` | Async Trading 212 + Yahoo candidate validation & persisted list |
| **Tax** | `GET /tax/rules`, `/tax/netherlands`, `/tax/netherlands/export`, `/tax/summary`, `/tax/report` | Netherlands Box 3 rules (`2024–2030`), computation (`year`, `has_fiscal_partner`, `investments_override`, `cash_override`), CSV export |
| **Data & Export** | `GET /data-tools/cash-interest`, `POST .../estimate` | Interest period history + daily/annual interest calculation |
| | `POST /data-tools/manual-holdings`, `/manual-transactions` | Manual holdings and transactions (`MANUAL`) |
| | `GET /data-tools/export.csv`, `POST /data-tools/import.csv` | Dataset CSV import/export (`holdings` \| `transactions` \| `dividends`) |
| | `GET /export/transactions`, `/dividends`, `/yahoo` | Raw CSV downloads |
| | `POST /export/stage`, `GET /export/stage/{id}` | In-memory 16-slot one-time download staging for client PDF/CSV exports |

---

## 8. Feature-by-Feature Client Breakdown & Desktop/Mobile Comparison

### 8.1 Desktop & Local Web SPA Features (`frontend/`)

- **Layout & Navigation**: Top navbar (version pill, GitHub release update banner, API latency & health indicator, T212 connection pill, Read-Only guard badge, Modern/Sketch switch, Display Preferences modal trigger, Lock Now trigger, Last Sync clock, `Sync Now` button + 8-step bar); 13-item left sidebar; `Read-Only Security` assurance card.
- **Themes & Accessibility ([frontend/src/index.css](file:///Users/sunil/Gitcode/DivYield/frontend/src/index.css), [ThemeContext.tsx](file:///Users/sunil/Gitcode/DivYield/frontend/src/context/ThemeContext.tsx))**:
  - **Styles**: `Modern` (clean Apple HIG card surfaces) vs `Sketch UI` (`24px` warm paper grid, `Architects Daughter` / `Patrick Hand` fonts, hard offset ink shadows, organic border radii).
  - **Appearances**: `Light` vs high-contrast `Dark` mode (`[data-mode="dark"]` & `[data-style="sketch"][data-mode="dark"]`).
  - **5 Color Gradings**: `Apple Blue` (`indigo`), `Forest Mint` (`emerald`), `Warm Amber` (`amber`), `Ruby Rose` (`rose`), `Ocean Teal` (`ocean`).
- **13 Core Views**:
  1. `Dashboard`: Interactive `SystemStatusBanner` (`Check status` latency/timestamp probe), 4 KPI `StatCards`, `AllocationChart` (sector donut), `DividendBarChart` (monthly Paid + Forecast), `TopHoldings` table.
  2. `Holdings & Income`: Search filter, `Show Closed Positions (N)` toggle (renders closed positions above open holdings when active), sortable 8-column positions table with Yield on Cost.
  3. `Orders & Activity`: Paginated (`limit=50`) filterable ledger (`ALL`, `BUY`, `SELL`, `DIVIDEND`, `CASH`, `INTEREST`).
  4. `Dividends & Payouts`: KPI cards, `DividendBarChart`, `ALL`/`RECEIVED`/`EXPECTED` status, year, and search filters.
  5. `Dividend Calendar`: Auto-jumps to closest upcoming/latest dividend month; `Month` Mon–Sun calendar grid, `List`, and `Year` 12-month matrix views; Day Popup modal + Expanded Stock Detail modal with external Yahoo link when `source === "YFINANCE"`.
  6. `Yield & Analytics`: Top-placed **Dividend Growth Overview (1Y & 5Y)** (`Dividend Growth, Last 12 months` & `Last 5 years per year` KPI cards with `(i)` tooltips, `Load Yahoo 5Y History Now` enrichment action, interactive Recharts `Assets Breakdown` donut with `5Y / year` vs `Last 12M YoY` toggle & clickable bucket drilldown, **Dividend Growth by Year (Year-on-Year)** cards for each trailing 12-month period, and **Realized Cash Dividends by Calendar Year**), followed by Interactive 3–20y Compounding Simulator, Sector Distribution, and Income by Holding.
  7. `Income Planner`: Distribution Stability card, 12-month matrix, gap-closing existing position recommendations, missing-day `New Dividend Stocks` suggestions (`Trading 212` links + background `Discover new stocks`).
  8. `Diversification`: SVG Score Gauge (`0–100`), HHI/Effective Holdings, 4 pillar scores, expandable Sector & Country tables, Dividend Income Risk table, Recommendations.
  9. `Reports`: Monthly/Yearly statements, `Summary` vs `Detailed` view parity, Sector/Country donuts, Monthly Dividend Stream, MoM/YoY table, All-Years Calendar Matrix, Detailed Holdings/Previous Years/Transactions/Dividends tables, branded PDF & CSV download.
  10. `Tax Estimator (NL)`: Year & Fiscal Partner controls, What-If valuation overrides, Deemed Return breakdown, 5-step calculation guide, CSV export.
  11. `Data Tools & CSV`: Cash Interest Estimator, Manual Holdings/Transactions forms, bulk CSV import & exports.
  12. `API Connections`: Trading 212 key/secret/environment configuration, live read-only connection probe, 4-step `SetupGuideModal`.
  13. `Settings`: Base currency preference, Tax jurisdiction, Manual/Daily sync scheduler, App Lock password management, Application Info & Update Check, toggleable `Application Logs & Network Diagnostics` with path creation & Copy Path, and Danger Zone (`Clear Database` vs `Factory Reset`).

### 8.2 Native Android App Features (`mobile/`)

Conserves screen space into an 8-tab horizontally scrollable bottom bar (`Overview`, `Holdings`, `Calendar`, `Planner`, `History`, `Diversification`, `Reports`, `Settings`):
- **Desktop Parity Implemented**: Interactive animated clockwise-sweep `Portfolio Allocation` donut (pure React Native `Animated` native-driver arcs matching `Total Portfolio Value`), `Monthly Dividends` year picker, `Holdings` (`Positions` + `Income` views + `Show Closed Positions` `<Switch>`), Mon–Sun `CalendarView` with Day Modal, 12-month `PlannerView` (with yield/price sort dropdown & Stocks/ETFs sections + 29 starter candidates), merged `HistoryView` (auto-deduping T212 dividend transactions), `AnalyticsView` (Div Score + top-placed animated **Dividend Growth Overview (1Y & 5Y)**, **Assets Breakdown** donut with `5Y / yr` vs `12M YoY` toggle & asset drilldown, **Dividend Growth by Year (Year-on-Year)**, Historical Dividend Growth, and Compounding Simulator), and `ReportsView` (`Monthly`/`Yearly`, `Summary`/`Detailed`, MoM/YoY, All-Years Matrix, CSV/Statement `Share.share`).
- **Mobile-Exclusive Features**: Local 9:00 AM payout reminders (`expo-notifications`, up to 30 next events), 24h WorkManager background sync + discovery, 4-digit PIN & Biometric Lock (`LockScreen`), and 4-hour throttled GitHub `.apk` update checker.

### 8.3 Desktop vs Android Capability Matrix

| Capability | Desktop / Web | Android App |
|---|---|---|
| **Trading 212 Read-Only Sync + Live FX** | Yes (`rust/`) | Yes (`mobile/src/services/sync.ts`) |
| **Yahoo Finance Sectors & Forecast** | Yes (`8` workers, 10y chart + cached profiles) | Yes (`8` workers, 10y chart + cached profiles + 24h catalog cache + incremental pagination) |
| **Dividend Growth (12M, 5Y, YoY & Breakdown Donut)** | Yes (1Y/5Y KPIs, Recharts donut + drilldown, 5Y YoY) | Yes (1Y/5Y KPIs, Animated donut + drilldown, 5Y YoY) |
| **Portfolio Allocation Donut on Overview** | Yes (Recharts hover donut) | Yes (`Animated` native sweep & tap selection) |
| **Holdings + Closed Positions Toggle** | Yes (Table + Switch) | Yes (`Positions` & `Income` cards + `<Switch>`) |
| **Income Planner + Missing-Day Discovery** | Yes (with Stability tooltip) | Yes (with Sort & Stocks/ETFs filter + 29 starter candidates) |
| **Diversification Score & Simulator** | Yes (4-pillar HHI engine) | Yes (simplified heuristic + interactive simulator) |
| **Reports (`Summary`/`Detailed`, MoM, Matrix)** | Yes (PDF w/ charts + BOM CSV) | Yes (Native UI + `Share.share` CSV/text; no PDF) |
| **Netherlands Box 3 Tax Estimator** | Yes | No |
| **Data Tools (Cash Interest, Manual, CSV Import)** | Yes | Export-all CSV only |
| **Themes** | Modern / Sketch, Light / Dark, 5 Colors | Modern / Sketch (Light only) |
| **App Lock** | Local alphanumeric password | 4-digit PIN + Biometrics (auto-lock on resume) |
| **Diagnostic Log Path Toggle** | Yes (`divyield.log` in Settings) | No |

---

## 9. Known Implementation Notes & Shortcuts

Documented directly from source inspection (`AGENTS.md` `shortcut:` items and observed edge cases):

1. **No Official Declared vs Estimated Distinction**: Because Yahoo's unauthenticated `chart` endpoint omits upcoming declaration/ex-date feeds (and `quoteSummary` returns HTTP `401 Invalid Crumb` without a cookie/crumb handshake), all future projections are extrapolated (`last_date + step`) and stored uniformly as `EXPECTED`.
2. **Historical Reporting Valuations (`shortcut:`)**: Until `portfolio_snapshots` accumulates daily sync captures, past period-end valuations replay historical trades using the last trade price `<= period_end` (fallback `holdings.current_price` / `average_price`), labeled `approximate` or `partial`. Snapshots are captured only during full syncs, not manual entry edits.
3. **Desktop Reporting Cash-Flow `type` Matching**: `services/reporting.rs` classifies `"DEPOSIT"`, `"WITHDRAW"`, `"INTEREST_ON_FREE_CASH"`, `"LENDING_INTEREST"`, and `"FEE"`, whereas `t212_sync.rs` currently stores Trading 212 cash movements as `"CASH"` / `"INTEREST"` (so broker-synced deposits/withdrawals/interest are skipped by the period statement buckets unless normalized or tagged individually).
4. **Tax Estimator Query Parameter Mismatch**: [TaxEstimatorView.tsx](file:///Users/sunil/Gitcode/DivYield/frontend/src/components/tax/TaxEstimatorView.tsx) sends query keys `tax_year`, `custom_investments`, `custom_cash`, while [frontend/src/lib/api.ts](file:///Users/sunil/Gitcode/DivYield/frontend/src/lib/api.ts) (`fetchNetherlandsTax`) & [rust/src/routes/tax.rs](file:///Users/sunil/Gitcode/DivYield/rust/src/routes/tax.rs) read `year`, `investments_override`, and `cash_override` (falling back cleanly to default `2025` / live DB values when mismatched keys are ignored). In addition, `DividendCalendarView.tsx` multiplies `dividend_yield` by `100` (`(yld * 100).toFixed(2)%`) even though synced yields are already stored in percentage units (`0–100`).
5. **App Password & PIN Storage**: Desktop stores `app_password` as plaintext inside Fernet-encrypted `.secrets.enc`; Mobile stores `dy_app_lock_pin` via encrypted `expo-secure-store` (not PBKDF2-salted).
6. **Sector Enrichment Reuse (`shortcut:`)**: Desktop and Mobile skip re-fetching Yahoo `profile`/`sector`/`industry` once populated in `holdings`; future Yahoo sector reclassifications require clearing or manually updating the row.
