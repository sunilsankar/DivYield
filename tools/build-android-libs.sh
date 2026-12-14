#!/usr/bin/env bash
# Builds the DivYield core (Rust) for the Android ABIs and leaves the
# libraries in mobile/android-libs/<abi>/libdivyield.so.
#
# The Expo config plugin (mobile/plugins/withRustCore.js) copies them into the
# generated Android project, so run this before `npx expo prebuild`.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SDK="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$HOME/Library/Android/sdk}}"
NDK_VERSION="${NDK_VERSION:-28.2.13676358}"
NDK="$SDK/ndk/$NDK_VERSION"

if [ ! -d "$NDK" ]; then
  echo "NDK $NDK_VERSION not found in $SDK/ndk" >&2
  exit 1
fi

PREBUILT="$(ls -d "$NDK"/toolchains/llvm/prebuilt/* | head -1)"
OUT="$ROOT/mobile/android-libs"

# target triple | clang wrapper | android abi
TARGETS=(
  "aarch64-linux-android|aarch64-linux-android24-clang|arm64-v8a"
  "armv7-linux-androideabi|armv7a-linux-androideabi24-clang|armeabi-v7a"
  "i686-linux-android|i686-linux-android24-clang|x86"
  "x86_64-linux-android|x86_64-linux-android24-clang|x86_64"
)

for entry in "${TARGETS[@]}"; do
  IFS='|' read -r target clang abi <<<"$entry"
  echo "==> $target ($abi)"
  mkdir -p "$OUT/$abi"

  env_name="$(echo "$target" | tr 'a-z-' 'A-Z_')"
  export "CARGO_TARGET_${env_name}_LINKER=$PREBUILT/bin/$clang"
  export "CC_${target//-/_}=$PREBUILT/bin/$clang"
  export "AR_${target//-/_}=$PREBUILT/bin/llvm-ar"

  cargo build \
    --manifest-path "$ROOT/rust/Cargo.toml" \
    --release \
    --no-default-features \
    --target "$target"

  cp "$ROOT/rust/target/$target/release/libdivyield.so" "$OUT/$abi/libdivyield.so"
done

echo "==> libraries in $OUT"
