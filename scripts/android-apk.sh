#!/usr/bin/env bash
# Produce a sideloadable ARM64 APK using the local Android development key.
set -euo pipefail
cd "$(dirname "$0")/.."
: "${ANDROID_HOME:?Set ANDROID_HOME to the Android SDK directory}"
: "${NDK_HOME:?Set NDK_HOME to the Android NDK directory}"
tools="$ANDROID_HOME/build-tools/${BUILD_TOOLS_VERSION:-37.0.0}"
key="$HOME/.android/debug.keystore"
if [[ ! -f "$key" ]]; then
  echo "Build an Android debug APK first to generate the standard development keystore." >&2
  exit 1
fi
bash scripts/prepare-node.sh
node_modules/.bin/tauri android build --apk --target aarch64 --split-per-abi --ci
apk=src-tauri/gen/android/app/build/outputs/apk/arm64/release/app-arm64-release-unsigned.apk
out=Rustube-arm64.apk
"$tools/apksigner" sign --ks "$key" --ks-key-alias androiddebugkey --ks-pass pass:android --key-pass pass:android --out "$out" "$apk"
"$tools/apksigner" verify --verbose "$out"
"$tools/zipalign" -c -P 16 4 "$out"
python3 scripts/check-engine.py "$out"
sha256sum "$out"
