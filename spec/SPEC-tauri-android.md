# Spec: Tauri v2 Android Build — V1

## Objective

Ship the desktop DivYield app as an Android application built from the **same Rust
binary and the same React frontend**, so phone and desktop share one codebase,
one API surface (`/api/v1`) and one database schema.

User story: as a DivYield user, I install the Android APK, enter my Trading 212
credentials once, and get the same portfolio, dividend calendar (received +
forecast), analytics and tax views as on the desktop — synced from Trading 212
and enriched by Yahoo Finance.

Success looks like: an installable APK that upgrades the previously published
React Native build, runs on a real arm64 phone, and passes the emulator smoke
test on every CI run.

## Tech Stack

- Rust 2021, `axum` + `tokio` + `rusqlite`/`r2d2` (existing backend, unchanged)
- Tauri v2 (already used for the desktop shell) with the `android` target
- React 19 + Vite + Tailwind (existing frontend, **no changes required**)
- SQLite in the Android app-private files dir; secrets in the Fernet-encrypted
  file (no OS keychain, per the earlier decision)

New dependency (the only one): `ndk-context` — to resolve the app-private files
dir on Android.

## Commands

```bash
# Toolchain (once)
rustup target add aarch64-linux-android x86_64-linux-android
export ANDROID_HOME="$HOME/Library/Android/sdk"
export ANDROID_NDK_HOME="$ANDROID_HOME/ndk/<installed-version>"

# Generate the Android project (output committed under rust/gen/android)
cd rust && ../frontend/node_modules/.bin/tauri android init

# Build (frontend first: the SPA is embedded at compile time)
cd frontend && npm run build
cd ../rust && ../frontend/node_modules/.bin/tauri android build --apk

# Build a single ABI (emulator)
../frontend/node_modules/.bin/tauri android build --apk --target x86_64-linux-android

# Emulator smoke test
~/Library/Android/sdk/emulator/emulator -avd dytest64 -no-window -no-audio \
  -no-boot-anim -gpu swiftshader_indirect -no-snapshot -port 5554 &
adb wait-for-device
adb shell getprop sys.boot_completed        # wait for 1
adb install -r rust/target/release/bundle/android/.../app-universal-release.apk
adb shell monkey -p com.divyield.app -c android.intent.category.LAUNCHER 1
adb logcat -b crash

# Tests (unchanged suites must stay green)
cargo test --manifest-path rust/Cargo.toml --all-targets
cd frontend && npx tsc --noEmit && npm test -- --run
```

## Project Structure

```
rust/
  gen/android/            → generated Tauri Android project (committed)
  src/main.rs              → desktop + Android bootstrap (cfg-gated)
  src/config.rs            → data_dir(): OS app-data dir on Android
  src/lib.rs, src/routes/, src/services/, src/providers/   → unchanged core
frontend/                  → unchanged, shared by desktop and Android
mobile/                    → React Native app, KEPT until a real-device test
spec/SPEC-tauri-android.md → this spec
```

## Code Style

One snippet showing the pattern (cfg-gated platform branch, no abstractions):

```rust
// rust/src/main.rs
#[cfg(target_os = "android")]
const ANDROID_PORT: u16 = 1430; // fixed: the webview URL is baked into the manifest-time config

#[cfg(target_os = "android")]
fn android_data_dir() -> std::path::PathBuf {
    // shortcut: ndk-context resolves the app-private files dir; upgrade to
    // Tauri's path resolver if we ever need scoped storage paths.
    ndk_context::android_context()
        .expect("android context")
        .files_dir()
}
```

Conventions: `#[cfg(...)]` branches stay small and delegate to shared code;
deliberate shortcuts carry a `shortcut:` comment naming the ceiling and the
upgrade path; no new abstractions beyond what the platform needs.

## Testing Strategy

| Level | Tool | What it covers |
|---|---|---|
| Rust unit/integration | `cargo test --all-targets` (existing 45) | API contract, sync pipeline, DB, CSV, tax, analytics — plus new pure helpers for the Android port/paths (host-runnable) |
| Frontend | `vitest` (21) + `tsc --noEmit` | unchanged frontend still passes |
| Android build | `tauri android build --apk` in CI | the APK compiles for arm64 + x86_64 |
| Android runtime | Emulator `dytest64` smoke test | launch without crash, SPA renders, API answers, sync populates data |

Coverage expectation: no new host-testable logic without a test; Android-only
branches are covered by the emulator smoke test (documented, repeatable steps
above) and by keeping the platform-specific code minimal.

## Boundaries

- **Always**: run `cargo test --all-targets`, `tsc --noEmit` and `vitest` before
  committing; keep the desktop build working; keep the frontend untouched; use an
  honest User-Agent for providers.
- **Ask first**: adding dependencies (beyond `ndk-context`), changing the app
  identifier, introducing a release keystore / Play Store, deleting `mobile/`.
- **Never**: commit secrets, keystores or the local `.secret.key`; grant the app
  cleartext traffic to anything other than `127.0.0.1`; ship an APK that has not
  passed the emulator smoke test.

## Success Criteria

1. `tauri android build --apk` produces an installable APK for `aarch64` (and
   `x86_64` for the emulator).
2. On the emulator: the app launches, `logcat -b crash` is empty, the webview
   renders the SPA, `/api/v1` answers, and a sync populates holdings and
   dividend events (received + forecast).
3. **Zero frontend source changes** — the same `frontend/` build serves desktop
   and Android.
4. The Android manifest allows cleartext **only** to `127.0.0.1` (network
   security config, not a blanket flag).
5. The app's SQLite DB, Fernet secret file and secret key live in the
   app-private files dir; uninstalling removes them.
6. CI `build-android` produces `DivYield-Android.apk` and publishes it with the
   desktop installers.
7. Desktop is unaffected: `cargo test --all-targets` (45) green, `tsc` clean,
   `vitest` green, the packaged macOS app still launches and serves the API.
8. The APK installs **over** the published React Native build (same application
   id `com.divyield.app`, versionCode greater than 6).

## Out of Scope (Deferred)

- Responsive / mobile-specific UI — the desktop layout is shown as-is until a
  dedicated mobile layout pass (V2).
- Play Store release and a proper release keystore — alpha ships a debug-signed
  sideloaded APK (V2).
- Push notifications — no background service (V2).
- Deleting the React Native `mobile/` app — kept until the user has tested the
  Tauri build on a real phone (V2).
- iOS — Tauri v2 supports it, but the desktop is the only Apple target today (V3).
- Scheduled/background sync on Android — sync is on demand and once at launch.

## Open Questions

- Does wry allow `WebviewUrl::External` in an Android **release** build? The
  desktop shell already uses it; if Android rejects it, the fallback is a
  fixed-URL config window + a one-line frontend API-base hook + the app origin
  added to the CORS allow-list. Validated on the emulator in the first
  implementation task.
- Exact mechanism for the Android `versionCode` in the generated Gradle project
  (must be > 6 to upgrade the RN build).
