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

## Known limitations

- **Yahoo Finance**: the backend uses Yahoo's public chart and search JSON
  endpoints (no crumb/cookie handshake, no browser impersonation). The forward
  dividend rate and the official announced dividend date are not exposed by
  those endpoints, so the annual dividend is the trailing 12 months of payouts
  and projected dates are `last payout + step`.
- **Trailing ticker**: `GET /transactions` returns an empty ticker for rows
  with a NULL ticker.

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
