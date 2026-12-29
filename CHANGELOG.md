# Changelog

All notable changes to DivYield are documented in this file.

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
