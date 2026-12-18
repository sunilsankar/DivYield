# Tasks: Tauri v2 Android Build (spec/SPEC-tauri-android.md)

- [x] **T1 — Android toolchain (local)**
  - Acceptance: `rustup target list --installed` includes `aarch64-linux-android` and `x86_64-linux-android`; `java -version` reports 17; `ANDROID_HOME` and `ANDROID_NDK_HOME` point at `~/Library/Android/sdk` and its `ndk/<version>`.
  - Verify: `rustup target add aarch64-linux-android x86_64-linux-android`; `ls $ANDROID_HOME/ndk`.
  - Files: none (machine setup only).

- [x] **T2 — Generate and configure the Android project**
  - Acceptance: `rust/gen/android` exists and is committed; `identifier` is `com.divyield.app` in `rust/tauri.conf.json`; the generated Gradle `versionCode` is > 6.
  - Verify: `cd rust && ../frontend/node_modules/.bin/tauri android init`; `apkanalyzer manifest version-code <apk>` later; `grep -rn "com.divyield.app" rust/gen/android`.
  - Files: `rust/tauri.conf.json`, `rust/gen/android/**`, `rust/.gitignore`.

- [x] **T3 — Android runtime branch**
  - Acceptance: on Android the process binds `127.0.0.1:1430` and the webview loads `http://127.0.0.1:1430`; `data_dir()` resolves to the app-private files dir; the manifest permits cleartext to `127.0.0.1` only; the desktop build is unaffected.
  - Verify: `cargo build --release --target aarch64-linux-android`; `cargo test --all-targets`; `grep -A5 networkSecurityConfig rust/gen/android/app/src/main/AndroidManifest.xml`.
  - Files: `rust/src/main.rs`, `rust/src/config.rs`, `rust/Cargo.toml`, `rust/gen/android/app/src/main/AndroidManifest.xml`, `rust/gen/android/app/src/main/res/xml/*.xml`.

- [x] **T4 — Sync at launch (Android only)**
  - Acceptance: on Android, when credentials exist and the last successful sync is older than 24 h, a background sync starts at app start; no sync when there are no credentials; desktop behaviour unchanged.
  - Verify: `cargo test --all-targets` (new unit test for the staleness gate); manual check in the emulator after entering credentials.
  - Files: `rust/src/main.rs`, `rust/src/services/combined_sync.rs`, `rust/tests/`.

- [x] **T5 — Emulator smoke test**
  - Acceptance: the x86_64 APK installs on AVD `dytest64`, launches with an empty crash log, renders the SPA, answers `/api/v1`, and a sync populates holdings and dividends (received + forecast).
  - Verify: the command sequence in the spec's "Commands" section; `adb logcat -b crash` empty; `adb shell screencap` per screen.
  - Files: none (validation only).

- [x] **T6 — CI Android build**
  - Acceptance: `.github/workflows/release.yml` builds the APK with `tauri android build --apk` on ubuntu (JDK 17, Android SDK + NDK, licences accepted) and uploads `DivYield-Android.apk`; the publish job includes it in the release assets.
  - Verify: a CI run of the re-pushed `v0.9.0-alpha2` tag is green and the release lists the APK.
  - Files: `.github/workflows/release.yml`.

- [x] **T7 — Docs and release**
  - Acceptance: README / docs/DEVELOPMENT.md / docs/INSTALLATION.md describe the Android build, the per-device data model and the emulator smoke-test commands; the `v0.9.0-alpha2` release carries the new Android build.
  - Verify: `git ls-remote --tags origin`; release assets listed via the GitHub API.
  - Files: `README.md`, `docs/DEVELOPMENT.md`, `docs/INSTALLATION.md`, `docs/SPECIFICATION.md`.

- [ ] **T8 — Retire the React Native app** (deferred until a real-device test)
  - Acceptance: `mobile/` removed and the repo/CI have no React Native references.
  - Verify: `grep -rIl "expo\|react-native" --exclude-dir=node_modules .` returns nothing.
  - Files: `mobile/**`, `.github/workflows/release.yml`, `README.md`, `docs/*`.
