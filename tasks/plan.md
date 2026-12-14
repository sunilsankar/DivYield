# Plan: Tauri v2 Android Build (spec/SPEC-tauri-android.md)

## Components and dependencies

| # | Component | Depends on | Notes |
|---|---|---|---|
| 1 | Local toolchain | — | rustup android targets, JDK 17, ANDROID_HOME/NDK env |
| 2 | Android project (`rust/gen/android`) | 1 | `tauri android init`; identifier `com.divyield.app`; versionCode > 6 |
| 3 | Android runtime branch | 2 | fixed port 1430, `WebviewUrl::External`, app-private data dir, cleartext-to-127.0.0.1 only |
| 4 | Sync at launch | 3 | Android-only, Rust side, 24 h staleness gate |
| 5 | Emulator validation | 3, 4 | x86_64 APK on AVD `dytest64` |
| 6 | CI + release | 5 | `build-android` → `tauri android build --apk`; publish with the desktop assets |
| 7 | Docs | 5 | README / DEVELOPMENT / INSTALLATION |

Dependency direction is linear: 1 → 2 → 3 → 4 → 5 → 6 → 7. Only the docs
(7) can be written in parallel with CI work (6).

## Implementation order and rationale

1. **Toolchain** — everything else fails without the targets and NDK. Cheap,
   reversible, no repo changes.
2. **`tauri android init`** — generates the Gradle project, `AndroidManifest.xml`
   and the Kotlin activity; all later Android work edits these files. Committed
   (Tauri's own template gitignores `gen/`, but the Android project must be
   reproducible in CI without a generator step, and versionCode lives there).
3. **Runtime branch** — the heart of the work. Two sub-parts that can be done in
   one pass: `main.rs` (bind 1430 + create the webview with the external URL)
   and `config.rs` (`data_dir()` → `ndk_context` files dir), plus the manifest
   network-security-config for cleartext to 127.0.0.1 only.
4. **Sync at launch** — small, isolated, Android-only; runs the existing
   `spawn_sync` pipeline when credentials exist and the last sync is > 24 h old.
5. **Emulator validation** — the gate that proves the whole approach, including
   the `WebviewUrl::External` open question. If wry rejects external URLs on
   Android release builds, the fallback (config window URL + one-line frontend
   API-base hook + CORS origin) is applied here and re-validated.
6. **CI** — mirrors the desktop job: JDK 17 + Android SDK + NDK, `tauri android
   build --apk`, artifact rename to `DivYield-Android.apk`, same
   publish-release job. The existing release-delete step makes re-pushing the
   `v0.9.0-alpha2` tag replace the published release.
7. **Docs** — the Android build/run commands and the per-device data model.

## Risks and mitigations

| Risk | Mitigation |
|---|---|
| wry refuses `WebviewUrl::External` in Android release builds | validated first on the emulator; fallback is a fixed URL in the generated window config + a one-line API-base hook in `frontend/src/lib/api.ts` + the app origin added to the CORS allow-list |
| `versionCode` must exceed 6 (the RN build) to upgrade in place | set explicitly in `rust/gen/android/app/build.gradle.kts`; verified with `apkanalyzer manifest version-code` |
| Local JDK/NDK missing or too old | CI uses temurin 17; locally install temurin 17 if needed (ask first) |
| Headless emulator ANR dialogs swallow input | known workaround: tap the clock icon ("Wait") before driving the UI |
| APK size / build time | the Tauri APK is expected to be smaller than the 77 MB RN build; not a blocker |
| Desktop regressions from shared code | `cargo test --all-targets`, `tsc --noEmit` and `vitest` run at every task boundary; the Android changes are `cfg`-gated |

## Verification checkpoints

- after 3: `cargo build --release --target aarch64-linux-android` compiles.
- after 5: emulator smoke test passes (launch, no crash, SPA renders, API
  answers, sync populates data) — screenshots kept out of the repo.
- after 6: CI run green and `DivYield-Android.apk` present in the release
  assets next to the MSI and DMG.
- final: desktop app still launches and serves the API; the three published
  installers are downloadable.

## Out of scope

See the spec's "Out of Scope (Deferred)" — responsive UI, Play Store, push
notifications, deleting `mobile/`, iOS, background sync.
