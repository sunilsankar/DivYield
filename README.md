# <img src="assets/icon.svg" height="42" align="top" alt="DivYield"> DivYield 📈
If it is useful to you, you can click on the ```Star``` in the upper right corner of this repo to show your support. 

> **A fast, smooth, local-first portfolio & dividend tracker with strict read-only security.**

DivYield connects to your **Trading 212** account with **strict read-only permissions** and enriches your holdings with **Yahoo Finance** dividend data. It gives you a complete view of your actual received dividends, forward cashflow forecasts, diversification health, and Netherlands Box 3 wealth tax estimates.

Available as a **native desktop application** (Windows), a **native mobile app** (Android), and a **local web dashboard**.

---

## 📸 Screenshots & Visual Preview

### 💻 Desktop Application

<div align="center">

#### Portfolio Overview & Dashboard
![Desktop Dashboard](docs/assets/desktop-dashboard.jpg)

<br/>

#### Interactive Dividend Calendar
![Desktop Dividend Calendar](docs/assets/desktop-calendar.jpg)

<br/>

#### API Connections & Permissions
![Desktop API Connections](docs/assets/desktop-connections.jpg)

</div>

<br/>

### 📱 Android Mobile App

The Android app is the **same Tauri + Rust build as the desktop**: the Rust core
runs the API on the device, the React app is served from it, and the data lives
in the app-private directory. The phone shows the desktop layout — a dedicated
mobile layout is on the backlog.

---

## 🚀 Pre-Built Downloads

Get the pre-compiled standalone app directly from [GitHub Releases](https://github.com/sunilsankar/DivYield/releases):

| Platform | Installer / Package | Features |
| :--- | :--- | :--- |
| 🪟 **Windows** | [`DivYield-Windows.msi`](https://github.com/sunilsankar/DivYield/releases) | MSI Installer with custom directory, Desktop shortcut, and uninstaller |
| 🍏 **macOS** | [`DivYield-macOS-Universal.dmg`](https://github.com/sunilsankar/DivYield/releases) | Universal DMG (Apple Silicon & Intel), drag-to-Applications |
| 📱 **Android** | [`DivYield-Android.apk`](https://github.com/sunilsankar/DivYield/releases) | Tauri + Rust build, on-device SQLite, same UI as the desktop app |
| 🌐 **Web** | Self-hosted via Axum + Vite | Local browser dashboard at `localhost:8000` |

---

## 🌟 Key Features

### 🛡️ 1. Strict Read-Only Security & App Lock
- **No Mutation Capability**: Code-level allowlist explicitly blocks and rejects order placement, buying, selling, or money transfers.
- **Encrypted Storage**: Credentials are never stored in browser storage (`localStorage`) or plaintext database. Every platform uses an **AES-256 Fernet encrypted file** (`data/.secrets.enc`, key stored with `0600` permissions).
- **Desktop Password Protection**: Lock the desktop app with an encrypted local password and instant lock button.
- **Local-First Privacy**: Your portfolio and dividend history remain 100% on your device in SQLite (WAL mode).

### 🔔 2. Upcoming Dividend Tracking
- **Forecast & Received Tracking**: the calendar distinguishes between verified cash received from Trading 212 and upcoming forward dividend events enriched by Yahoo Finance.
- **On-Device Only**: no push servers, no tracking, no battery drain — the forecast comes from the same sync that runs on your device.

### 📅 3. Visual Dividend Calendar
- **Interactive 31-Day Grid**: Visual calendar showing payment dates, individual ticker payouts, day totals, company names, and direct Trading 212 CDN stock logos.
- **Forecast & Received Tracking**: Distinguishes between verified cash received from Trading 212 and upcoming forward dividend events enriched by Yahoo Finance.
- **Smart Month Selection**: Auto-jumps to active dividend months and features day drawers to inspect high-volume payout dates.

### 🧾 4. Order & Activity History
- **Read-Only Activity Log**: shows synchronized Trading 212 orders, dividend receipts, deposits, withdrawals, and interest.
- **Simple Filters**: Switch between all activity, order executions, and cash/dividend history.

### ⚖️ 5. Portfolio Diversification & Risk Engine
- **Diversification Health Score (0–100)**: Composite rating assessing holding balance, sector spread, income spread, and asset count.
- **Concentration Analysis**: Calculates the Herfindahl-Hirschman Index (HHI) and highlights concentration warnings when single positions exceed 15% or sectors exceed 25%.
- **Geographic & Income Breakdown**: Evaluates currency exposure (USD, EUR, GBP) and ranks top income-generating assets.

### 📈 6. Forward Planning & Compounding Simulator
- **Multi-Year Compounding Engine**: Simulates dividend reinvestment (DRIP), annual dividend growth (CAGR), periodic cash contributions, and capital appreciation.
- **Annual Run-Rate & TTM**: Tracks Trailing 12 Months (TTM) income and projected 12-month forward annual dividend run-rate.

### 🇳🇱 7. Netherlands Box 3 Wealth Tax Estimator
- **Versioned Tax Rules**: Built-in statutory schedules for 2024, 2025, and 2026.
- **Deemed Return Calculations**: Accounts for bank savings vs. investment deemed yields, single vs. fiscal partner tax-free allowances, and 15% creditable dividend withholding tax.
- **Audit Export**: Generates compliant CSV tax estimate exports with legal disclaimers.

### 🎨 8. Modern Apple HIG UI & Theme Switcher
- **Apple Human Interface Guidelines (HIG)**: Crisp San Francisco typography, flush sidebar navigation, and fluid transitions.
- **Dual Aesthetic Modes**: Instantly toggle between the clean **Modern Apple UI** and a playful **Hand-Drawn Sketch UI**.
- **Color Grading**: 5 custom palettes (Indigo Slate, Forest Mint, Warm Amber, Ruby Rose, Ocean Teal).

---

## 🔑 Trading 212 API Setup

DivYield requires an **API Key** and **API Secret** generated from your Trading 212 account. It runs strictly on read permissions.

> ⚠️ **Mandatory Credentials**: Both the **API Key** and **API Secret** are required to establish an authenticated connection with Trading 212.

### Generating Your API Credentials:
1. Log in to your Trading 212 account on the web or mobile app.
2. Go to **Settings > API (Beta)** and click **Generate API Key**.
3. Toggle the following permissions:

| Permission | Setting | Purpose |
| :--- | :--- | :--- |
| **Account data** | **ON** | Fetches account currency, cash balances, and equity |
| **History** | **ON** | Core historical access permission |
| **History - Dividends** | **ON** | Ingests verified cash dividend payments |
| **History - Orders** | **ON** | Ingests filled order history |
| **History - Transactions**| **ON** | Ingests deposits, withdrawals, and interest |
| **Metadata** | **ON** | Resolves company names, ISINs, and exchange listings |
| **Pies - Read** | **ON** | Reads portfolio pie allocations |
| **Portfolio** | **ON** | Retrieves current open positions and cost bases |
| **Orders - Execute** | ⛔ **OFF** | **STRICTLY FORBIDDEN** — Must remain off |
| **Pies - Write** | ⛔ **OFF** | **STRICTLY FORBIDDEN** — Must remain off |

4. Copy the generated **API Key** and **API Secret** into DivYield's **Settings > API Connections** and click **Save Key**.
5. Click **Sync Now** to populate your portfolio!

---

## 🛠️ Architecture & Tech Stack

```text
┌────────────────────────────────────────────────────────┐
│               DivYield Client Interfaces               │
├──────────────────────────┬─────────────────────────────┤
│   Desktop (Tauri + Rust) │    Mobile (Tauri + Rust)    │
│   Axum + React 19        │    Axum + React 19 (APK)    │
└────────────┬─────────────┴──────────────┬──────────────┘
             │                            │
   HTTP Read-Only Requests        Native API Requests
             ▼                            ▼
┌────────────────────────────────────────────────────────┐
│                 External Providers                     │
├────────────────────────────┬───────────────────────────┤
│  Trading 212 API (v0)      │  Yahoo Finance (chart +   │
│  Read-Only Allowlist       │  search endpoints, 6 req/s)│
└────────────────────────────┴───────────────────────────┘
```

- **Desktop & Web**:
  - **Frontend**: Vite, React 19, TypeScript, Tailwind CSS v4, Recharts, Lucide Icons.
  - **Backend**: Rust 2021, `axum`, `tokio`, `rusqlite` (bundled SQLite, WAL mode), `reqwest`.
  - **Packaging**: Tauri v2 for the desktop shell and the Windows MSI / macOS DMG installers.
- **Mobile (Android)**:
  - **Same stack**: Tauri v2 + the same Rust core and React app; the phone serves the API on `127.0.0.1:1430` and loads it in the system webview.
  - **Persistence**: SQLite in the app-private directory (`/data/data/com.divyield.app/files`).

---

## 💻 Local Development Setup

### 1. Clone the Repository
```bash
git clone https://github.com/sunilsankar/DivYield.git
cd DivYield
```

### 2. Backend Setup (Rust)
```bash
cd rust
cargo run --release -- --port 8000
```
The API is served at `http://127.0.0.1:8000` and the built React app at the same origin.

### 3. Frontend Setup
In a new terminal:
```bash
cd frontend
npm install
npm run dev
```
The web dashboard will be available at `http://localhost:5173` (Vite proxies `/api` to `127.0.0.1:8000`).

### 4. Native Desktop Runner
To run the packaged desktop app locally:
```bash
# Build frontend first
cd frontend && npm run build && cd ..

# Launch desktop app (window + local API)
cd rust && cargo run --release
```

### 5. Android App Setup (Tauri)
```bash
# Requires: JDK 17, Android SDK + NDK, rustup android targets
rustup target add aarch64-linux-android x86_64-linux-android
export ANDROID_HOME="$HOME/Library/Android/sdk"

cd frontend && npm run build && cd ..
cd rust && ../frontend/node_modules/.bin/tauri android build --apk
```

---

## 🧪 Automated Testing

DivYield includes test suites verifying read-only enforcement, calculation accuracy, and API contracts.

```bash
# Rust backend test suite
cargo test --manifest-path rust/Cargo.toml --all-targets

# Frontend vitest suite (15 tests)
npm --prefix frontend test -- --run
```

---

## 📁 Repository Structure

```text
DivYield/
├── .github/workflows/       # CI/CD: Automated Windows and Android release pipeline
├── assets/                  # Brand SVG, PNG, ICO, and ICNS assets
├── rust/                    # Rust backend + Tauri desktop & Android shells
│   ├── src/
│   │   ├── main.rs          # CLI entrypoint (--port, --server-only, --worker-once)
│   │   ├── lib.rs           # Axum router (/api/v1) and embedded SPA serving
│   │   ├── db.rs            # SQLite WAL schema, settings and sync-job lease
│   │   ├── providers/       # Trading 212 read-only provider & allowlist
│   │   ├── services/        # Sync orchestrator, Yahoo enrichment, tax, scheduler
│   │   ├── routes/          # API v1 routes (portfolio, dividends, analytics, ...)
│   │   └── yahoo.rs         # Yahoo chart/search client with rate limiting
│   ├── tests/               # Rust integration tests
│   └── gen/android/         # Generated Tauri Android project (committed)
├── frontend/
│   ├── src/
│   │   ├── components/      # UI components (dashboard, calendar, holdings, etc.)
│   │   ├── context/         # ThemeContext (Modern vs Sketch, color grading)
│   │   ├── hooks/           # useBodyScrollLock and responsive utilities
│   │   └── lib/api.ts       # Type-safe client for API v1
│   └── tests/               # Frontend Vitest suites
├── mobile/                  # Legacy React Native app (kept until the Tauri APK is tested on a device)
│   ├── src/
│   │   ├── components/      # Material 3 screens (Dashboard, Calendar, History, Holdings)
│   │   └── services/        # Local SQLite database & secure credentials storage
│   └── app.json             # Expo configuration & app identity
```

---

## 🔒 Security & Privacy Notice

DivYield is strictly local-first and read-only:
- Your credentials never leave your local device.
- All calculations, tax estimates, and projections are computed locally.
- DivYield estimates are for planning purposes and do not constitute official financial or tax advice.

---

## 📄 License

Licensed under the [Apache License, Version 2.0](LICENSE).
