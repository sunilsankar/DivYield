# DivYield Installation & Deployment Guide

This document provides complete instructions for installing, configuring, and deploying DivYield across different environments:
1. [Prerequisites & System Requirements](#prerequisites--system-requirements)
2. [Local Development Setup](#local-development-setup)
3. [Building Standalone Desktop Applications (macOS DMG & Windows EXE)](#building-standalone-desktop-applications)
4. [Production Server Deployment (Linux, Nginx & Systemd)](#production-server-deployment)
5. [Connecting Broker & Market APIs](#connecting-broker--market-apis)
6. [Security & Data Storage Architecture](#security--data-storage-architecture)
7. [Troubleshooting & FAQ](#troubleshooting--faq)

---

## Pre-Compiled Desktop & Mobile Installers (Recommended)

If you just want to run DivYield without compiling from source, download the pre-compiled installer for your operating system from the latest [GitHub Releases](https://github.com/sunilsankar/DivYield/releases):

| Platform | Recommended Installer | Details |
|---|---|---|
| **Android (7.0+)** | `DivYield-Android.apk` | Standalone APK for Android phones and tablets. Direct side-load install. Built with Tauri v2 + Rust (same app as the desktop), on-device SQLite. |
| **Windows 10 / 11** | `DivYield-Windows.msi` | Native Windows Installer. Installs to Program Files with Start Menu and Desktop shortcuts and uninstaller. *(Portable `DivYield-Windows.zip` also available)* |
| **macOS (Universal)** | `DivYield-macOS-Universal.dmg` | Native Universal disk image for both Apple Silicon (M1/M2/M3/M4) and Intel Macs. Drag to Applications. *(Portable `DivYield-macOS-Universal.zip` also available)* |

---

## Prerequisites & System Requirements

### Hardware Requirements
- **Memory**: Minimum 2 GB RAM (4 GB recommended)
- **Disk Space**: ~500 MB for source code, dependencies, and build artifacts
- **Architecture**: x86_64 or ARM64 (Apple Silicon M1/M2/M3/M4 supported natively)

### Supported Operating Systems
- **macOS**: 11.0 (Big Sur) or newer
- **Windows**: Windows 10, Windows 11 (64-bit)
- **Linux**: Ubuntu 20.04+, Debian 11+, Fedora 36+, Arch Linux

### Software Dependencies
- **Rust**: 1.88+ (stable toolchain)
- **Node.js**: Version 18.0 or newer
- **npm** (bundled with Node.js) or **pnpm**
- **Git**

---

## Local Development Setup

### 1. Clone the Repository

```bash
git clone git@github.com:sunilsankar/DivYield.git
cd DivYield
```

### 2. Frontend Dependencies

```bash
cd frontend
npm install
npm run build   # the Rust binary embeds frontend/dist
cd ..
```

### 3. Backend (Rust)

The backend is a single Rust crate; it creates and migrates the SQLite
database (`data/divyield.db`, gitignored) on first start.

```bash
cd rust
cargo run --release -- --server-only --port 8000
```

- API Base URL: `http://localhost:8000`
- Health check: `http://localhost:8000/api/v1/health`

### 4. Frontend Dev Server

In a separate terminal window:

```bash
cd frontend

# Start Vite hot-reloading development server
npm run dev
```

The web dashboard is now live at **`http://localhost:5173`**; Vite proxies
`/api` to `127.0.0.1:8000`.

### 5. Run Test Verification Suites

```bash
# Run the Rust backend and security tests
cargo test --manifest-path rust/Cargo.toml --all-targets

# Run the frontend unit tests (from frontend directory)
cd frontend
npm test -- --run

# Run TypeScript typecheck & production build check
npm run build
```

---

## Building Standalone Desktop Applications

DivYield is packaged with **Tauri v2**: a native window (WebView) around the
Rust binary, which serves both the API and the embedded React build.

### 1. Build the React Frontend

```bash
cd frontend
npm run build
cd ..
```
This writes the production distribution to `frontend/dist/`.

### 2. Build the Desktop Bundle

```bash
cd rust
../frontend/node_modules/.bin/tauri build
```

### 3. Output Artifacts

- **macOS (`rust/target/release/bundle/dmg/DivYield-macOS-universal.dmg`)**:
  - Installable disk image with the application bundle.
- **Windows (`rust/target/release/bundle/msi/DivYield-Windows.msi`)**:
  - Native MSI installer.

### How the Desktop App Operates
- It finds an available ephemeral port using OS socket binding (`port=0`), avoiding conflicts with existing services.
- It serves `/api/v1` and the embedded React build from one tokio runtime.
- It opens a native window (1280×800, minimum 900×600) without browser address bars.
- It redirects database storage and encrypted secret keys to the user's OS application directory:
  - macOS: `~/Library/Application Support/DivYield/`
  - Windows: `%APPDATA%\DivYield\`
  - Linux: `~/.local/share/DivYield/`

---

## Building & Installing the Android Application

DivYield ships an Android application built with **Tauri v2** and the **same Rust core and React frontend as the desktop app**. The Rust process runs the API on the device (`127.0.0.1:1430`), the webview loads it, and the database lives in the app-private directory. The phone shows the desktop layout; a dedicated mobile layout is on the backlog.

### 1. Installing Pre-Built APK on Your Phone

1. Download **`DivYield-Android.apk`** from [GitHub Releases](https://github.com/sunilsankar/DivYield/releases) directly on your Android device (or transfer it from your computer via USB/AirDrop/Google Drive).
2. Open the downloaded `.apk` file using your file manager or browser download manager.
3. If prompted with *"For your security, your phone is not allowed to install unknown apps from this source"*, tap **Settings** and toggle **Allow from this source**.
4. Tap **Install** and then **Open**.
5. Open **Settings** in the sidebar, add your Trading 212 API key with read-only permissions, and tap **Sync Now**. The first sync also runs automatically at launch.

### 2. Building Android APK from Source

Prerequisites: Node.js 20+, JDK 17, Android SDK (platform `android-37`, build-tools `36.0.0`, NDK `28.2.13676358`) and the Rust Android targets.

```bash
# 1. Rust Android targets
rustup target add aarch64-linux-android x86_64-linux-android
export ANDROID_HOME="$HOME/Library/Android/sdk"

# 2. Build the frontend (the SPA is embedded in the binary)
cd frontend && npm ci && npm run build && cd ..

# 3. Build the APK
cd rust
../frontend/node_modules/.bin/tauri android build --apk

# 4. The output APK is generated at:
# rust/gen/android/app/build/outputs/apk/universal/release/app-universal-release.apk
```

`--target x86_64` builds the emulator ABI only, `--target aarch64` the phone ABI.

---

## Production Server Deployment

To deploy DivYield as a self-hosted web service on a Linux server:

### 1. Build Static Web Assets

```bash
cd frontend
npm install
npm run build
```

### 2. Build the Rust Binary

```bash
cd ../rust
cargo build --release
```

The binary embeds the frontend build and serves `/api/v1` plus the SPA from
the same origin.

### 3. Systemd Service Unit

Create `/etc/systemd/system/divyield.service`:

```ini
[Unit]
Description=DivYield Portfolio & Dividend Backend
After=network.target

[Service]
Type=simple
User=www-data
Group=www-data
WorkingDirectory=/var/www/DivYield/rust
Environment=DIVYIELD_DATA_DIR=/var/lib/divyield
ExecStart=/var/www/DivYield/rust/target/release/divyield --server-only --port 8000
Restart=always
RestartSec=5

[Install]
WantedBy=multi-user.target
```

Enable and start the service:

```bash
sudo mkdir -p /var/lib/divyield
sudo chown -R www-data:www-data /var/lib/divyield
sudo systemctl daemon-reload
sudo systemctl enable divyield
sudo systemctl start divyield
```

### 4. Nginx Reverse Proxy Configuration

Create `/etc/nginx/sites-available/divyield.conf`:

```nginx
server {
    listen 80;
    server_name divyield.yourdomain.com;

    # Static React frontend
    location / {
        root /var/www/DivYield/frontend/dist;
        index index.html;
        try_files $uri $uri/ /index.html;
    }

    # API endpoints routed to the Rust backend
    location /api/ {
        proxy_pass http://127.0.0.1:8000;
        proxy_http_version 1.1;
        proxy_set_header Upgrade $http_upgrade;
        proxy_set_header Connection "upgrade";
        proxy_set_header Host $host;
        proxy_set_header X-Real-IP $remote_addr;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;
    }

    # API Documentation (optional, can be restricted by IP)
    location ~ ^/(docs|redoc|openapi.json) {
        proxy_pass http://127.0.0.1:8000;
        proxy_set_header Host $host;
    }
}
```

Enable the configuration and reload Nginx:

```bash
sudo ln -s /etc/nginx/sites-available/divyield.conf /etc/nginx/sites-enabled/
sudo nginx -t
sudo systemctl reload nginx
```

---

## Connecting Broker & Market APIs

After opening DivYield, click **Settings > API Connections** in the sidebar:

### 1. Trading 212 API Credentials (Strict Read-Only)

1. Open your Trading 212 mobile app or web platform: **Settings > API (Beta)**.
2. Generate an API Key with the following permissions:
   ```text
   Account data              ON
   History                   ON
   History - Dividends       ON
   History - Orders          ON
   History - Transactions    ON
   Metadata                  ON
   Pies - Read               ON
   Portfolio                 ON
   Orders - Execute         OFF  <-- MUST BE OFF (Forbidden)
   Pies - Write             OFF  <-- MUST BE OFF (Forbidden)
   ```
   *Note: DivYield's security layer strictly rejects order execution and trade manipulation.*
3. Copy your **API Key** and **API Secret** into the DivYield connection form.
4. Choose **Live** or **Practice/Demo** environment.
5. Click **Test Connection** to verify access, then **Save Credentials**.

### 2. Automatic Market & Dividend Enrichment (Yahoo Finance)

DivYield includes built-in financial enrichment via Yahoo Finance with rate limiting and currency normalization. No secondary paid API key or subscription is required:
- Automatically resolves instrument tickers and exchange suffixes (`.AS`, `.DE`, `.L`, `.PA`, etc.).
- Computes dividend yields, payment frequencies, and forward calendar dividend projections.
- Maps sectors, industries, and asset diversification metrics automatically.

---

## Security & Data Storage Architecture

- **Zero Plaintext Credentials**: API keys and tokens are stored in a local Fernet-encrypted file (`data/.secrets.enc`) whose key (`data/.secret.key`) has file permission `0600`. No OS keychain access is required.
- **Strict Read-Only Enforcement**: DivYield code contains an explicit allowlist of permissible Trading 212 endpoints. Any request containing trading verbs (`order`, `buy`, `sell`, `cancel`, `transfer`) is blocked by both software rules and automated security tests.
- **Local SQLite Database**: All portfolio holdings, transactions, and dividend records are stored locally in `data/divyield.db`. No financial data is sent to external servers other than direct read queries to Trading 212 and Yahoo Finance.

---

## Troubleshooting & FAQ

### 1. "error: linker `cc` not found"
Install the Rust toolchain and a C compiler:
```bash
rustup update stable
xcode-select --install        # macOS
```

### 2. Trading 212 Connection Test Returns "invalid_credentials"
- Verify whether your key is for the **Live** or **Practice/Demo** environment and toggle the environment selector accordingly.
- Ensure both **API Key** and **API Secret** are entered correctly (Trading 212 API v0 uses HTTP Basic Authentication).
- Confirm the IP address running DivYield is permitted if you set IP whitelisting in Trading 212.

### 3. Port Already in Use (Web Dev)
If port 8000 is occupied, run the backend on another port:
```bash
cd rust && cargo run --release -- --server-only --port 8001
```
Then configure the frontend proxy in `frontend/vite.config.ts` or set `VITE_API_URL=http://localhost:8001`.
*(The desktop application automatically finds an unused port).*

---

## License

DivYield is licensed under the **Apache License, Version 2.0**. See the [LICENSE](../LICENSE) file for terms and conditions.
