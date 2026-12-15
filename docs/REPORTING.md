# Reporting — Spec & Plan

Status: proposed (awaiting user approval)

## Objective

Add a **Reporting** feature: for any completed calendar month or year, view a
statement of the portfolio as it stood **at the end of that period** and export
it as CSV (detailed rows) or PDF (formatted report with charts). Includes
dashboard-style summaries, the period's transactions and dividend payments,
and diversification broken down by holding, sector, and country — with all
stocks listed under each grouping. Two view modes: **short** (summary + charts)
and **detailed** (everything + full tables). Audience: personal use, single user.

## Capability Map

| Module | Responsibility | Depends on |
|---|---|---|
| `report-history` | Period-end holdings, report payloads, snapshots (Rust) | holdings, transactions, dividend_events |
| `report-exports` | CSV + PDF export builders (frontend) | `report-history` API |
| `reporting-ui` | Period picker, short/detailed preview, export buttons | `report-history`, `report-exports` |

Build order: `report-history` → `report-exports` → `reporting-ui`.

## Assumptions (veto any)

1. **Past valuations are approximate.** No price history is stored. Period-end
   shares are exact (transaction replay from 2023-12-19, which covers the full
   account history). Period-end value uses each ticker's last trade price at or
   before period end (fallback: current price), labeled "approximate" in the
   report. From launch onward, exact valuations come from snapshots.
   `shortcut: no historical daily prices; past period-end value is last-trade
   price. Upgrade path: record daily prices from the Yahoo sync and revalue.`
2. **Snapshots going forward.** A `portfolio_snapshots` table records each
   holding's quantity/price/value/sector after every sync run (deduped per day).
   A period-end report prefers the latest snapshot ≤ period end (exact);
   otherwise falls back to replay (approximate).
3. **CSV = one cash-flow table** (period transactions + dividend payments,
   columns matching the existing transactions CSV). Holdings/diversification
   live in the PDF. Adding a holdings CSV later is trivial.
4. **PDF is generated client-side** with `jspdf` + `jspdf-autotable` (2 new
   frontend deps). Charts render via the existing Recharts components, then
   SVG → PNG → embedded in the PDF. Server-side PDF crates cannot render
   charts without rasterization; this is the smallest path that keeps graphs.
5. **Country breakdown** derives from ticker/exchange suffix using the same
   logic `DiversificationView` already uses. No schema change.
6. **Amounts are as stored** (Trading 212 account currency, EUR base).
7. **Completed periods only**: months where the month has ended; years where
   the year has ended. 2023 is offered as partial (data starts 2023-12-19).

## Data Model (Rust)

New table in `rust/src/db.rs` `SCHEMA_SQL` (migration, IF NOT EXISTS):

```sql
CREATE TABLE IF NOT EXISTS portfolio_snapshots (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    snap_date TEXT NOT NULL,             -- YYYY-MM-DD (UTC)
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
```

- Sync pipeline (in `rust/src/services/`) upserts one row per holding per UTC
  day after a successful sync.
- Period-end resolver (`rust/src/services/reporting.rs`):
  1. Snapshot path: latest snapshot rows ≤ period end → exact values + sector.
  2. Replay path: `SUM(quantity)` of BUY/SELL per ticker ≤ period end;
     price = last BUY/SELL price for that ticker ≤ period end, else
     `holdings.current_price`; sector from `holdings`. Holdings with quantity
     but no replayable BUY history (incomplete inception) are excluded and the
     report flags `coverage: "partial"` listing them.

## API (`/api/v1`, read-only SQLite, freshness metadata)

- `GET /api/v1/reports/periods` → `{ months: ["2023-12"…"2026-11"], years: ["2023","2024","2025"] }` (completed only; derived from transaction dates).
- `GET /api/v1/reports/{year}` → annual report payload.
- `GET /api/v1/reports/{year}/{month}` → monthly report payload.
  Future periods → 404. Payload (both endpoints, same shape):

```json
{
  "period": "2025", "period_label": "2025",
  "as_of": "2026-12-15T…", "coverage": "exact|approximate|partial",
  "missing_history": ["tickers…"],
  "summary": {
    "value_at_period_end": 0.0, "deposits": 0.0, "withdrawals": 0.0,
    "buys": 0.0, "sells": 0.0, "fees": 0.0,
    "dividends_received": 0.0, "interest_received": 0.0
  },
  "dividends": [{ "ticker", "payment_date", "amount", "currency" }],
  "transactions": [{ "date", "type", "ticker", "quantity", "price", "amount", "fees", "currency", "notes" }],
  "holdings_at_end": [{ "ticker", "name", "quantity", "price", "market_value", "sector", "currency" }],
  "diversification": {
    "by_sector": [{ "sector", "value", "weight", "holdings": ["tickers…"] }],
    "by_country": [{ "country", "value", "weight", "holdings": ["tickers…"] }],
    "top_5_weight": 0.0, "hhi": 0.0, "holding_count": 0
  },
  "monthly_dividends": [{ "month", "received" }]
}
```

`monthly_dividends` covers the months inside the period (for charts); annual
reports get 12 bars, monthly reports get 1 (chart shows the month vs nothing —
the chart is shown only for annual periods; monthly shows the summary instead).

## Exports (frontend, `report-exports`)

- **CSV** (`src/lib/reportCsv.ts`, pure function, no deps): one table,
  columns `date,type,ticker,quantity,price,amount,fees,currency,notes`,
  rows = transactions + dividend payments (`type=DIVIDEND`). Downloaded as
  `divyield-report-2025.csv`.
- **PDF** (`src/lib/reportPdf.ts`): A4, jspdf + jspdf-autotable.
  Layout: header (period, generated date, coverage note) → summary stat grid →
  charts (sector donut, country donut, monthly dividend bars) → diversification
  tables (sector/country with all holdings listed, top holdings, concentration)
  → transactions table → dividends table. Short mode omits the three full
  tables. Charts: render Recharts components in an off-screen fixed-size
  container, serialize SVG → canvas at 2× → PNG → `doc.addImage`.

## UI (`reporting-ui`)

- New **Reports** entry in the existing nav.
- `frontend/src/components/reports/ReportsView.tsx`:
  - Period selector (completed months + years; partial 2023 labeled).
  - Short / Detailed toggle (short default).
  - Buttons: **Export CSV**, **Export PDF**.
  - Preview pane reusing dashboard patterns: summary stat cards, sector/country
    donuts, monthly dividend bars, holding-level breakdowns, transaction table
    (reuse `TransactionsView`-style rendering, read-only).
  - Coverage notice when `coverage != "exact"`.

## Plan / Tasks

1. **`report-history`** — `rust/src/db.rs` (snapshots table), `rust/src/services/reporting.rs` (replay, snapshot upsert hook, payload builder), `rust/src/routes/reporting.rs` (3 endpoints), snapshot capture call in the sync pipeline.
   - Tests: replay netting/boundaries, empty period, missing-history flag, snapshot prefer-over-replay; API tests for the 3 endpoints + 404; update `rust/tests/contract.rs`.
   - Verify: `cargo test --manifest-path rust/Cargo.toml --all-targets`.
2. **`report-exports`** — `frontend/src/lib/reportCsv.ts`, `frontend/src/lib/reportPdf.ts`, deps `jspdf`, `jspdf-autotable`.
   - Tests (vitest): CSV builder rows/escaping; PDF builder input handling (no jsdom render).
   - Verify: `npm test`, `npm run build` in `frontend/`.
3. **`reporting-ui`** — `ReportsView.tsx`, nav entry, fetch + preview + export wiring.
   - Verify: manual run against `data/divyield.db`, incl. a period before snapshots exist (all current periods) and short/detailed toggle.

## Success Criteria

- [ ] Monthly and annual reports for every completed period render without errors.
- [ ] Period-end holdings differ from today's holdings (replay/snapshot, never current state).
- [ ] Exact/approximate/partial coverage is shown honestly; nothing invented.
- [ ] CSV downloads open cleanly in Excel/Numbers.
- [ ] PDF downloads with charts, tables, and all holdings listed under sector and country groupings; short mode omits full tables.
- [ ] All existing Rust + frontend tests pass; `contract.rs` in sync; `git diff --check` clean.

## Out of Scope (Deferred)

- Historical daily price storage/revaluation (upgrade path for assumption 1).
- Portfolio value-over-time chart (needs price history).
- Holdings in CSV, tax reports, emailing, scheduled auto-reports.
- Multi-currency FX conversion improvements.

## Open Questions

1. Approve approximate past valuations until snapshots accumulate? (Assumption 1)
2. Approve CSV = single cash-flow table? (Assumption 3)
3. Approve `jspdf` + `jspdf-autotable` frontend deps? (Assumption 4)
