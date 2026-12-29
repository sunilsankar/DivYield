# <img src="assets/icon.svg" height="42" align="top" alt="DivYield"> DivYield 📈
If it is useful to you, you can click on the ```Star``` in the upper right corner of this repo to show your support. 

> **A fast, smooth, local-first portfolio & dividend tracker with strict read-only security.**

DivYield connects to your **Trading 212** account with **strict read-only permissions** and enriches your holdings with **Yahoo Finance** dividend data. It gives you a complete view of your actual received dividends, forward cashflow forecasts, monthly/yearly reports, diversification health, and Netherlands Box 3 wealth tax estimates.

Available as a **native desktop application** (Windows & macOS), a **native mobile app** (Android), and a **local web dashboard**.

> **Full Technical Documentation:** Read [docs/SPECIFICATION.md](docs/SPECIFICATION.md) or the formatted [docs/SPECIFICATION.pdf](docs/SPECIFICATION.pdf) for the complete architecture, financial calculation formulas, security model, SQLite schemas, REST API v1 reference, and client feature matrix.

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

The Android app (`mobile/`) is a **native React Native 0.86 / Expo 57 application** running entirely on-device: local `expo-sqlite` (`WAL` mode + `busy_timeout`), `expo-secure-store` for Trading 212 credentials and 4-digit PIN/biometric lock, Trading 212 + Yahoo Finance sync (with a 24h instruments catalog cache & incremental pagination early-stop), 24h WorkManager background sync, 9:00 AM payout reminders, animated Portfolio Allocation donut, closed positions toggle, Reports (`Summary` / `Detailed` + CSV share), Income Planner, and GitHub `.apk` update checks.

---

## 🚀 Pre-Built Downloads

Get the pre-compiled standalone app directly from [GitHub Releases](https://github.com/sunilsankar/DivYield/releases):

| Platform | Installer / Package | Features |
| :--- | :--- | :--- |
| 🪟 **Windows** | [`DivYield-Windows.msi`](https://github.com/sunilsankar/DivYield/releases) | Tauri v2 MSI Installer with Desktop shortcut and uninstaller |
| 🍏 **macOS** | [`DivYield-macOS-Universal.dmg`](https://github.com/sunilsankar/DivYield/releases) | Universal DMG (Apple Silicon & Intel), native Save As downloads |
| 📱 **Android** | [`DivYield-Android.apk`](https://github.com/sunilsankar/DivYield/releases) | Native React Native / Expo APK with on-device SQLite, biometrics & reports |
| 🌐 **Web** | Self-hosted via Axum + Vite | Local browser dashboard at `localhost:8000` |

---

## 🌟 Key Features

### 🛡️ 1. Strict Read-Only Security, App Lock & Diagnostics
- **No Mutation Capability**: Code-level allowlist explicitly blocks and rejects order placement, buying, selling, or money transfers.
- **Encrypted Storage**: Credentials are never stored in browser storage (`localStorage`) or plaintext database. Desktop/Web uses a **Fernet-encrypted file** (`data/.secrets.enc`, AES-128-CBC + HMAC-SHA256, key stored with `0600` permissions); Android uses hardware-backed `expo-secure-store`.
- **App Lock**: Desktop protects access with an encrypted local password and instant lock button; Android supports a **4-digit PIN + Biometric unlock** that re-locks when backgrounded.
- **Toggleable Network & App Diagnostics**: File logging (`divyield.log`) is disabled by default and can be toggled on/off in Settings without exposing credentials.
- **Local-First Privacy**: Your portfolio and dividend history remain 100% on your device in SQLite (`WAL` mode).

### 🔔 2. Upcoming Dividend Tracking & Income Planner
- **Forecast & Received Tracking**: Distinguishes between verified cash received from Trading 212 (`RECEIVED`) and upcoming forward dividend events projected from Yahoo Finance (`EXPECTED`).
- **12-Month Income Planner**: Identifies gap months below your monthly average and discovers missing-day dividend candidates from the Trading 212 catalog + Yahoo Finance.
- **On-Device Alerts**: Android schedules local 9:00 AM payout reminders (`expo-notifications`) and 24-hour WorkManager background syncs.

### 📅 3. Holdings, Closed Positions & Visual Dividend Calendar
- **Open & Derived Closed Positions**: View open holdings with Yield on Cost, and toggle **Show Closed Positions** on both Desktop and Android to audit realized gains/losses from sell history.
- **Interactive Calendar**: Switch between **Month**, **List**, and **Year** views with payment dates, day totals, and Trading 212 CDN logos.
- **Smart Month Selection**: Auto-jumps to active dividend months and opens day detail drawers.

### 📊 4. Reports, Statements & PDF / CSV Exports
- **Monthly & Yearly Statements**: Exact daily-snapshot or transaction-replay valuations, portfolio allocation breakdown, **Monthly Dividend Stream**, **MoM / YoY** tables, and an **All-Years Dividend Calendar Matrix**.
- **Summary vs. Detailed Modes**: Switch between executive summaries and full payout/transaction ledgers on both Desktop and Android.
- **Exports**: Desktop generates branded A4 **PDF** reports (with native macOS Save As / file download) and UTF-8 BOM **CSV** files; Android exports statements and CSVs via native Share sheet.

### ⚖️ 5. Portfolio Diversification & Risk Engine
- **Diversification Health Score (0–100)**: Composite 4-pillar rating assessing holding balance, sector spread, income spread, and asset count.
- **Concentration Analysis**: Calculates the Herfindahl-Hirschman Index (HHI) and highlights concentration warnings when single positions exceed 15% or sectors exceed 25%.
- **Geographic & Income Breakdown**: Evaluates country/currency exposure and ranks top income-generating assets.

### 📈 6. Forward Planning & Compounding Simulator
- **Multi-Year Compounding Engine**: Simulates dividend reinvestment (DRIP), annual dividend growth (CAGR), periodic cash contributions, and capital appreciation (`3–20y` Interactive Simulator on Desktop & Android).
- **Annual Run-Rate & TTM**: Tracks Trailing 12 Months (TTM) income and projected 12-month forward annual dividend run-rate.

### 🇳🇱 7. Netherlands Box 3 Wealth Tax Estimator
- **Versioned Tax Rules**: Built-in statutory schedules for 2024, 2025, and 2026+.
- **Deemed Return Calculations**: Accounts for bank savings vs. investment deemed yields, single vs. fiscal partner tax-free allowances, and 15% creditable dividend withholding tax.
- **Audit Export**: Generates compliant CSV tax estimate exports with legal disclaimers.

### 🎨 8. Modern Apple HIG UI, Dark Mode & Theme Switcher
- **Apple Human Interface Guidelines (HIG)**: Clean typography, responsive sidebar / tab navigation, and animated **Portfolio Allocation** charts on both Desktop and Android.
- **Light & Dark Appearances + Dual Aesthetic Modes**: Switch cleanly between **Light Mode** and high-contrast **Dark Mode**, and between **Modern Apple UI** and **Hand-Drawn Sketch UI**.
- **Color Grading**: 5 custom palettes (Apple Blue, Forest Mint, Warm Amber, Ruby Rose, Ocean Teal).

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
┌─────────────────────────────────────────────────────────────┐
│                DivYield Client Interfaces                   │
├─────────────────────────────┬───────────────────────────────┤
│   Desktop (Tauri v2 + Rust) │   Android (React Native 0.86) │
│   Axum (/api/v1) + React 19 │   Expo 57 + expo-sqlite (WAL) │
└──────────────┬──────────────┴───────────────┬───────────────┘
               │                              │
     HTTP Read-Only Requests        Direct Native Requests
               ▼                              ▼
┌─────────────────────────────────────────────────────────────┐
│               External Read-Only Providers                  │
├─────────────────────────────┬───────────────────────────────┤
│  Trading 212 API (v0)       │  Yahoo Finance JSON API       │
│  GET Allowlist (Orders OFF) │  Chart + Search (6 req/s)     │
└─────────────────────────────┴───────────────────────────────┘
```

*(Note: EODHD is retired and not used; SQLite in WAL mode is the local operational source of truth on both clients.)*

- **Desktop & Web**:
  - **Frontend**: Vite, React 19, TypeScript, Tailwind CSS v4, Recharts, Lucide Icons, `jsPDF` + `jspdf-autotable`.
  - **Backend**: Rust 2021, `axum`, `tokio`, `rusqlite` (bundled SQLite, WAL mode), `reqwest`, Fernet vault.
  - **Packaging**: Tauri v2 for Windows MSI (`DivYield-Windows.msi`) and macOS Universal DMG (`DivYield-macOS-Universal.dmg`).
- **Mobile (Android)**:
  - **Runtime**: React Native 0.86 / Expo 57 (`mobile/`) with `expo-sqlite` (`WAL` + `busy_timeout`), `expo-secure-store`, `expo-local-authentication`, `expo-background-task`, `expo-notifications`, and `react-native-svg`.
  - **Sync Engine**: Direct on-device TypeScript Trading 212 + Yahoo Finance sync with 24h instruments catalog cache and incremental pagination early-stop.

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

### 5. Android App Setup (Expo / React Native)
```bash
# Requires: Node 20+, JDK 17, Android SDK
cd mobile && npm install

# Verify mobile TypeScript
npx tsc --noEmit

# Generate Android project and build release APK
npx expo prebuild --platform android --non-interactive
cd android && ./gradlew assembleRelease
```

---

## 🧪 Automated Testing

DivYield includes test suites verifying read-only enforcement, SQLite persistence, calculation accuracy, diagnostics logging, and API contracts.

```bash
# Rust backend test suite (unit + integration)
cargo test --manifest-path rust/Cargo.toml --all-targets

# Frontend vitest suite & production build
npm --prefix frontend test -- --run
npm --prefix frontend run build

# Mobile TypeScript check
cd mobile && npx tsc --noEmit
```

---

## 📁 Repository Structure

```text
DivYield/
├── .github/workflows/       # CI/CD: Automated Windows, macOS, and Android release pipeline
├── assets/                  # Brand SVG, PNG, ICO, and ICNS assets
├── docs/
│   ├── SPECIFICATION.md     # Complete v1.0.0 architecture, math & feature spec
│   └── SPECIFICATION.pdf    # Formatted A4 specification document
├── rust/                    # Rust backend + Tauri desktop shell
│   ├── src/
│   │   ├── main.rs          # CLI entrypoint (--port, --server-only, --worker-once)
│   │   ├── lib.rs           # Axum router (/api/v1), Tauri window & download staging
│   │   ├── db.rs            # SQLite WAL schema, settings and sync-job lease
│   │   ├── logger.rs        # Toggleable rotating file diagnostics (divyield.log)
│   │   ├── providers/       # Trading 212 read-only provider & allowlist
│   │   ├── services/        # Sync orchestrator, Yahoo enrichment, reports, planner, scheduler
│   │   ├── routes/          # API v1 routes (portfolio, dividends, analytics, reports, tax...)
│   │   └── yahoo.rs         # Yahoo chart/search client with rate limiting
│   └── tests/               # Rust integration & API contract tests
├── frontend/
│   ├── src/
│   │   ├── components/      # Desktop/Web views (Dashboard, Calendar, Holdings, Reports, ...)
│   │   ├── context/         # ThemeContext (Modern vs Sketch, Light/Dark, 5 palettes)
│   │   ├── hooks/           # useBodyScrollLock and responsive utilities
│   │   └── lib/             # API v1 client and branded PDF/CSV report generator
│   └── tests/               # Frontend Vitest suites
└── mobile/                  # Native React Native / Expo Android app
    ├── src/
    │   ├── components/      # Screens (Overview, Holdings, Calendar, Planner, Reports, Analytics...)
    │   └── services/        # SQLite WAL, SecureStore lock, T212/Yahoo sync, WorkManager, alerts
    └── app.json             # Expo configuration & app identity (v1.0.0)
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
