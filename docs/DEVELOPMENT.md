# DivYield Development

## Requirements

- Node.js LTS
- npm
- Rust 1.88+ (stable toolchain) and the Tauri CLI
- Python 3.12+ (only for the legacy backend and the API parity harness)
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

# API only (headless, useful for the parity harness)
cargo run --release -- --server-only --port 8000
```

The Rust backend serves `/api/v1` and the React app from the same origin, so no
CORS configuration is needed in the packaged app.

## Legacy Python backend

The Python backend under `backend/` is kept as the reference implementation
while the Rust port is being validated; the parity harness diffs both.

```bash
cd backend
python -m venv .venv
source .venv/bin/activate
pip install -r requirements.txt
uvicorn app.main:app --reload
```

## Tests

Rust backend:

```bash
cargo test --manifest-path rust/Cargo.toml
```

API parity (boots both backends against one database and diffs the responses):

```bash
python rust/parity/check_parity.py
```

Frontend:

```bash
npm run test
```

E2E:

```bash
npm run test:e2e
```
