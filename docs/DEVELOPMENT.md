# DivYield Development

## Requirements

- Node.js LTS
- npm
- Rust 1.88+ (stable toolchain) and the Tauri CLI
- Git

## Frontend

```bash
cd frontend
npm install
npm run dev
```

## Backend (Rust)

```bash
cd rust

# Build frontend first (the backend embeds frontend/dist)
cd ../frontend && npm run build && cd ../rust

# Run the API + desktop shell
cargo run --release

# API only (headless, useful for CI)
cargo run --release -- --server-only --port 8000
```

The Rust backend serves `/api/v1` and the React app from the same origin, so no
CORS configuration is needed in the packaged app.

## Sync

`POST /api/v1/sync` starts a background run and returns immediately with
`{"status": "started"}`. The pipeline takes a few minutes (Trading 212 orders
and dividends, then Yahoo Finance enrichment), so the UI polls
`GET /api/v1/sync/status` for the progress (`current_step`, `total_steps`,
`step_message`, `is_syncing`) and the finished run (`last_result`).

`shortcut:` the run lives in the API process, so it stops if the app is
killed. The SQLite lease in `sync_jobs` keeps a crashed run from blocking the
next one for more than 10 minutes.

## Future investment discovery

A **separate** sync (`POST /api/v1/instruments/discover`) scans the Trading 212
catalog and validates every stock and ETF against Yahoo Finance; the ones with
a dividend paid in the last 460 days keep their payout days and months. The
candidates are stored in the `future_investment_candidates` setting and the
income planner uses them to suggest one instrument for every day of a month
that has no dividend. The daily auto sync also runs the discovery.

`shortcut:` one run validates 100 instruments; the rest needs the next run.

## Known limitations

- **Yahoo Finance**: the backend uses Yahoo's public chart and search JSON
  endpoints (no crumb/cookie handshake, no browser impersonation). The forward
  dividend rate and the official announced dividend date are not exposed by
  those endpoints, so the annual dividend is the trailing 12 months of payouts
  and projected dates are `last payout + step`.
- **Trailing ticker**: `GET /transactions` returns an empty ticker for rows
  with a NULL ticker.

## Versioning

Two versions are in play:

- **Release identity** (`rust/src/config.rs` `APP_VERSION`, the git tag, the
  mobile `versionName`): `1.0.0`. The update check compares this with the
  published release tag.
- **Bundle version** (`rust/Cargo.toml` and `rust/tauri.conf.json`):
  `1.0.0`. The MSI target rejects a non-numeric pre-release identifier, so
  pre-release installer versions carry a numeric build suffix when needed.

Keep both files in `rust/` on the same version; the Tauri CLI rewrites
`Cargo.toml` when they differ.

## Tests

Rust backend:

```bash
cargo test --manifest-path rust/Cargo.toml --all-targets
```

Frontend:

```bash
npm run test
```

E2E:

```bash
npm run test:e2e
```
