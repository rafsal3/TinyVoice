#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

NDK_HOME="${ANDROID_NDK_HOME:-${ANDROID_HOME:-$HOME/Android/Sdk}/ndk/28.2.13676358}"
TOOLCHAIN="$NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin"
GRADLE_BIN="${GRADLE_BIN:-$(find "$HOME/.gradle/wrapper/dists/gradle-8.14.5-bin" -name gradle -type f 2>/dev/null | head -n 1)}"
if [[ -z "$GRADLE_BIN" || ! -x "$GRADLE_BIN" ]]; then
  echo "missing cached gradle 8.14.5; set GRADLE_BIN" >&2
  exit 1
fi

echo "==> Building tinyvoice-jni staticlib for aarch64-linux-android (API 29, release)"
CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$TOOLCHAIN/aarch64-linux-android29-clang" \
CARGO_TARGET_AARCH64_LINUX_ANDROID_AR="$TOOLCHAIN/llvm-ar" \
CC_aarch64_linux_android="$TOOLCHAIN/aarch64-linux-android29-clang" \
cargo build --release --target aarch64-linux-android \
  --manifest-path core/tinyvoice-jni/Cargo.toml

ABIS="arm64-v8a"
if [[ "${1:-}" == "--all-abis" ]]; then
  rustup target add x86_64-linux-android
  CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER="$TOOLCHAIN/x86_64-linux-android29-clang" \
  CARGO_TARGET_X86_64_LINUX_ANDROID_AR="$TOOLCHAIN/llvm-ar" \
  CC_x86_64_linux_android="$TOOLCHAIN/x86_64-linux-android29-clang" \
  cargo build --release --target x86_64-linux-android \
    --manifest-path core/tinyvoice-jni/Cargo.toml
  ABIS="arm64-v8a,x86_64"
fi

echo "==> Building Android APK (ABIs: $ABIS)"
(cd android && "$GRADLE_BIN" --no-daemon -Ptinyvoice.abis="$ABIS" assembleDebug assembleRelease)

APK_DEBUG="android/app/build/outputs/apk/debug/app-debug.apk"
APK_RELEASE="android/app/build/outputs/apk/release/app-release-unsigned.apk"
ls -lh "$APK_DEBUG" "$APK_RELEASE"
sha256sum "$APK_DEBUG" "$APK_RELEASE"
