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
  mobile `versionName`): `0.9.0-alpha2`. The update check compares this with the
  published release tag.
- **Bundle version** (`rust/Cargo.toml` and `rust/tauri.conf.json`):
  `0.9.0-2`. The MSI target rejects a non-numeric pre-release identifier, so
  the installer version carries a numeric build suffix.

Keep both files in `rust/` on the same version; the Tauri CLI rewrites
`Cargo.toml` when they differ.

## Android (React Native app + Rust core)

The Android app is the **React Native app** in `mobile/` (Expo, RN 0.86) — the
same layout it always had. The Rust side is the same core as the desktop,
built as a **cdylib without the Tauri shell** and loaded by the Kotlin
application: `Core.start()` (`Java_com_divyield_app_Core_start` in
`rust/src/lib.rs`) starts the API on the **fixed** port `1430`, and the app
reads it from `http://127.0.0.1:1430`. The database and the encrypted secrets
live in `/data/data/com.divyield.app/files`.

```bash
rustup target add aarch64-linux-android armv7-linux-androideabi i686-linux-android x86_64-linux-android
export ANDROID_HOME="$HOME/Library/Android/sdk"

# 1. the core (Rust) for every ABI -> mobile/android-libs/<abi>/libdivyield.so
tools/build-android-libs.sh

# 2. the native project; the config plugin copies the core into jniLibs
cd mobile && npm ci && npx expo prebuild --platform android --no-install && cd ..

# 3. the APK
cd mobile/android && ./gradlew assembleRelease
```

The APK lands in `mobile/android/app/build/outputs/apk/release/`. The launcher
icon comes from `mobile/assets/android-icon-*.png` (the DivYield logo);
`mobile/app.json` points the adaptive icon at them.

Emulator smoke test:

```bash
~/Library/Android/sdk/emulator/emulator -avd dytest64 -no-window -no-audio -no-boot-anim -gpu swiftshader_indirect -no-snapshot -port 5554 &
adb wait-for-device && adb shell getprop sys.boot_completed
adb install -r mobile/android/app/build/outputs/apk/release/app-release.apk
adb shell am start -n com.divyield.app/.MainActivity
adb logcat -b crash          # must be empty
adb shell 'printf "GET /api/v1/health HTTP/1.0\r\n\r\n" | toybox nc 127.0.0.1 1430'
```

`shortcut:` the Android data dir is the hardcoded `/data/data/com.divyield.app/files` (the application id is fixed in `mobile/app.json`); upgrade to a JNI `getFilesDir()` call if the id ever becomes configurable. The release APK is signed with the React Native debug key so it installs over the previously published app — replace it with a real release key before any store release. The app talks to the core over plain HTTP on the loopback interface; upgrade to TLS if the core ever leaves the device.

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
