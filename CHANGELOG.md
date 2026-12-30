# Changelog

All notable changes to DivYield are documented in this file.

## [1.1.0] - 2026-12-30

### Added
- **Dividend Growth Overview (1Y & 5Y)** at the top of **Yield & Analytics** (Desktop/Web) and **Diversification** (Android):
  - **Dividend Growth, Last 12 months (YoY)** and **Dividend Growth, Last 5 years (% per year CAGR)** income-weighted KPI cards with explanatory tooltips and an inline **Load Yahoo 5Y History Now** enrichment trigger (`POST /api/v1/enrich`).
  - Interactive **Assets Breakdown** donut (`>11%/year`, `8-11%/year`, `5-8%/year`, `3-5%/year`, `<3%/year`) with a `5Y / year` vs `Last 12M YoY` toggle and clickable holding drilldown.
  - **Dividend Growth by Year (Year-on-Year)** breakdown across 5 trailing 12-month intervals (`YYYY · period (% YoY)`), persisted in SQLite (`div_growth_1y`, `div_growth_5y`, `div_growth_history`) from 10-year Yahoo chart history (`range=10y&interval=1mo`).
- Updated architecture specification (`docs/SPECIFICATION.md`) and 18-page PDF (`docs/SPECIFICATION.pdf`).

### Fixed
- Normalized pence/100x-quoted distributions (`normalize_annual_per_share` in `rust/` and `/ 100` guard in `mobile/`) before calculating `annual_dividend`, fixing 100x inflation on UK/ETP positions that distorted portfolio annual income and dividend growth weights.
- Excluded incomplete launch-year windows (`MONTHLY < 9`, `QUARTERLY < 3`, `SEMI_ANNUAL < 2`, `ANNUAL < 1` payouts) from 1Y, 5Y, and YoY calculations so new ETFs do not skew growth rates.

## [1.0.1] - 2026-12-29

### Security
- Resolved high-severity frontend dependency vulnerability **GHSA-wp8c-jm64-5g84** (`parse5` denial of service through incorrect low-surrogate pairing) by updating `parse5` (`8.0.1` -> `8.1.1`) and `entities` (`8.1.0` -> `9.0.0`) in `frontend/package-lock.json`, restoring a clean `npm audit --audit-level=high` pass.
- Resolved Rust dependency vulnerability **RUSTSEC-2026-0724** (`zbus` unknown header DoS) by updating `zbus` (`5.19.0` -> `5.19.2`, plus `zbus_macros`, `zvariant`, `zvariant_utils`) in `rust/Cargo.lock`, restoring a clean `cargo audit` pass.
- Added `.github/workflows/security.yml` (**Security Scanning**) covering frontend `npm audit`, Rust `cargo-audit`, Gitleaks secret scanning, and CodeQL static analysis for both `javascript-typescript` and `rust` (`build-mode: none`).

### Added
- Toggleable **Application Logs & Network Diagnostics** in Desktop Settings (`settings.diagnostics_enabled`, disabled by default), creating `divyield.log` with sanitized API/HTTP diagnostics when enabled.
- Complete v1.0.0 technical specification in `docs/SPECIFICATION.md` and `docs/SPECIFICATION.pdf`, plus updated `README.md`.

## [1.0.0] - 2026-12-20

### Added
- Desktop (Tauri v2 + Rust + React 19) and Native Android (React Native / Expo) v1.0.0 release with Trading 212 read-only sync, Yahoo Finance dividend projections, Monthly & Yearly Reports (`Summary`/`Detailed`, MoM/YoY, All-Years Calendar Matrix, branded PDF/CSV exports), Holdings Closed Positions toggle, Dark Mode, Income Planner, Diversification HHI scoring, and Netherlands Box 3 Wealth Tax estimator.
