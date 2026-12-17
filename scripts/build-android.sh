#!/usr/bin/env bash
# Build Sagra.tv on Linux or macOS.
# Requirements: Rust with Android targets, cargo-ndk, Android SDK 36,
# Android NDK, build-tools 36.0.0 and JDK 17.
set -euo pipefail

cd "$(dirname "$0")/.."

if ! command -v cargo >/dev/null 2>&1; then
  echo "error: cargo is not installed" >&2
  exit 1
fi
if [ -z "${ANDROID_HOME:-}" ] && [ -z "${ANDROID_SDK_ROOT:-}" ]; then
  echo "error: set ANDROID_HOME or ANDROID_SDK_ROOT" >&2
  exit 1
fi

export ANDROID_HOME="${ANDROID_HOME:-${ANDROID_SDK_ROOT}}"
if [ -z "${ANDROID_NDK_HOME:-}" ] && [ -d "$ANDROID_HOME/ndk" ]; then
  export ANDROID_NDK_HOME="$(ls -d "$ANDROID_HOME"/ndk/* | sort -V | tail -n 1)"
fi
export ANDROID_NDK_ROOT="${ANDROID_NDK_HOME:-${ANDROID_NDK_ROOT:-}}"
export ANDROID_JAR="$ANDROID_HOME/platforms/android-36/android.jar"
export ANDROID_BUILD_TOOLS_VERSION=36.0.0

echo "==> Unit tests for Rust core"
cargo test --manifest-path rust/Cargo.toml -p segra-core

echo "==> Building APKs and AAB"
chmod +x gradlew
./gradlew assembleDebug assembleRelease bundleRelease "$@"

echo "==> Outputs"
ls -lh app/build/outputs/apk/debug/ app/build/outputs/apk/release/ app/build/outputs/bundle/release/
