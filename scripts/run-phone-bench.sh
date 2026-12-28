#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

NDK_HOME="${ANDROID_NDK_HOME:-${ANDROID_HOME:-$HOME/Android/Sdk}/ndk/28.2.13676358}"
TOOLCHAIN="$NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$TOOLCHAIN/aarch64-linux-android29-clang"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_AR="$TOOLCHAIN/llvm-ar"
export CC_aarch64_linux_android="$TOOLCHAIN/aarch64-linux-android29-clang"

if [[ ! -x "$CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER" ]]; then
  echo "missing Android NDK linker: $CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER" >&2
  exit 1
fi

echo "==> Building tinyvoice-bench for aarch64-linux-android (API 29, release)"
cargo build --release --target aarch64-linux-android \
  --manifest-path core/tinyvoice-bench/Cargo.toml

BIN="core/tinyvoice-bench/target/aarch64-linux-android/release/tinyvoice-bench"
if [[ "${1:-}" == "--build-only" ]]; then
  echo "built: $BIN"
  ls -lh "$BIN"
  exit 0
fi

if [[ ! -f .cache/tinyasr/installed/en-ru-uk.tzf || ! -f .cache/tinyasr/installed/ta-te-kn-ml.tzf || ! -f .cache/tinyasr/installed/silero_vad.onnx ]]; then
  bash scripts/phase0-smoke.sh
fi

if ! adb devices | awk 'NR>1 && $2=="device" {found=1} END {exit !found}'; then
  echo "No authorized ADB device connected. Enable USB debugging, connect the reference Android phone, and re-run." >&2
  exit 2
fi

REMOTE="/data/local/tmp/tinyvoice-bench"
OUT="tests/results/phone-bench"
mkdir -p "$OUT"

echo "==> Device info"
{
  echo "model=$(adb shell getprop ro.product.model | tr -d '\r')"
  echo "manufacturer=$(adb shell getprop ro.product.manufacturer | tr -d '\r')"
  echo "android=$(adb shell getprop ro.build.version.release | tr -d '\r')"
  echo "sdk=$(adb shell getprop ro.build.version.sdk | tr -d '\r')"
  echo "soc=$(adb shell getprop ro.soc.model | tr -d '\r')"
  echo "abi=$(adb shell getprop ro.product.cpu.abi | tr -d '\r')"
  echo "cpu_capacity:"
  adb shell 'for f in /sys/devices/system/cpu/cpu*/cpu_capacity; do echo "$f=$(cat "$f")"; done' | tr -d '\r'
} | tee "$OUT/device.txt"

echo "==> Pushing benchmark binary, verified models, and public fixtures"
adb shell "rm -rf $REMOTE && mkdir -p $REMOTE"
adb push "$BIN" "$REMOTE/tinyvoice-bench"
adb push .cache/tinyasr/installed/silero_vad.onnx "$REMOTE/silero_vad.onnx"
adb push .cache/tinyasr/installed/en-ru-uk.tzf "$REMOTE/en-ru-uk.tzf"
adb push .cache/tinyasr/installed/ta-te-kn-ml.tzf "$REMOTE/ta-te-kn-ml.tzf"
adb push .cache/tinyasr/en-sample2-16k.wav "$REMOTE/en-sample2-16k.wav"
adb push .cache/tinyasr/ml-aana-15s.wav "$REMOTE/ml-aana-15s.wav"
adb shell "chmod +x $REMOTE/tinyvoice-bench"

if [[ -f .cache/tinyasr/installed/en-es-it-pt.tzf ]]; then
  adb push .cache/tinyasr/installed/en-es-it-pt.tzf "$REMOTE/en-es-it-pt.tzf"
fi

echo "==> Running phone benchmarks (big-core pinned, --low-cpu)"
for threads in 1 2 4; do
  echo "--- en file threads=$threads ---" | tee "$OUT/en-file-t${threads}.log"
  adb shell "$REMOTE/tinyvoice-bench --model $REMOTE/en-ru-uk.tzf --vad $REMOTE/silero_vad.onnx --wav $REMOTE/en-sample2-16k.wav --lang en --mode file --threads $threads --low-cpu --pin-big-cores" | tr -d '\r' | tee -a "$OUT/en-file-t${threads}.log"

  echo "--- ml file threads=$threads ---" | tee "$OUT/ml-file-t${threads}.log"
  adb shell "$REMOTE/tinyvoice-bench --model $REMOTE/ta-te-kn-ml.tzf --vad $REMOTE/silero_vad.onnx --wav $REMOTE/ml-aana-15s.wav --lang ml --mode file --threads $threads --low-cpu --pin-big-cores" | tr -d '\r' | tee -a "$OUT/ml-file-t${threads}.log"
done

echo "--- en live realtime (auto big cores, --low-cpu) ---" | tee "$OUT/en-live-rt.log"
adb shell "$REMOTE/tinyvoice-bench --model $REMOTE/en-ru-uk.tzf --vad $REMOTE/silero_vad.onnx --wav $REMOTE/en-sample2-16k.wav --lang en --mode live --low-cpu --pin-big-cores --realtime" | tr -d '\r' | tee -a "$OUT/en-live-rt.log"

echo "--- ml live realtime (auto big cores, --low-cpu) ---" | tee "$OUT/ml-live-rt.log"
adb shell "$REMOTE/tinyvoice-bench --model $REMOTE/ta-te-kn-ml.tzf --vad $REMOTE/silero_vad.onnx --wav $REMOTE/ml-aana-15s.wav --lang ml --mode live --low-cpu --pin-big-cores --realtime" | tr -d '\r' | tee -a "$OUT/ml-live-rt.log"

if [[ -f .cache/tinyasr/installed/en-es-it-pt.tzf ]]; then
  echo "--- en-es-it-pt file (auto big cores, --low-cpu) ---" | tee "$OUT/en-es-it-pt-file.log"
  adb shell "$REMOTE/tinyvoice-bench --model $REMOTE/en-es-it-pt.tzf --vad $REMOTE/silero_vad.onnx --wav $REMOTE/en-sample2-16k.wav --lang en --mode file --low-cpu --pin-big-cores" | tr -d '\r' | tee -a "$OUT/en-es-it-pt-file.log"
fi

echo "==> Results saved to $OUT/"
