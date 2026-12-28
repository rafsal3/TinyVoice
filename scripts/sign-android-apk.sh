#!/usr/bin/env bash
set -euo pipefail

if [[ $# -ne 2 ]]; then
  echo "usage: ANDROID_RELEASE_KEYSTORE=path ANDROID_RELEASE_PASSWORD=secret $0 unsigned.apk signed.apk" >&2
  exit 2
fi

: "${ANDROID_RELEASE_KEYSTORE:?set ANDROID_RELEASE_KEYSTORE to the private release keystore path}"
: "${ANDROID_RELEASE_PASSWORD:?set ANDROID_RELEASE_PASSWORD in the environment}"

input=$1
output=$2
if [[ ! -f "$input" || ! -f "$ANDROID_RELEASE_KEYSTORE" ]]; then
  echo "missing unsigned APK or release keystore" >&2
  exit 1
fi

mkdir -p "$(dirname "$output")"
apksigner sign \
  --ks "$ANDROID_RELEASE_KEYSTORE" \
  --ks-key-alias tinyvoice \
  --ks-pass env:ANDROID_RELEASE_PASSWORD \
  --key-pass env:ANDROID_RELEASE_PASSWORD \
  --out "$output" \
  "$input"
apksigner verify --verbose --print-certs "$output"
