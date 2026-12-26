#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
version=24.20.0
sha=c11b570621a67cadc718bc42376d9482a09336159b3dc5bcb43cc9634a12a97f
work="target/android-node/$version"
archive="$work/libnode.tar.gz"
runtime="$work/libnode_android_arm64"
bin="$NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin"
app=src-tauri/gen/android/app
libs="$app/runtimeLibs/arm64-v8a"
mkdir -p "$work" "$libs" "$app/src/main/assets"
if [[ ! -e "$archive" ]]; then
  curl -fLsS --retry 2 "https://github.com/lakutata/libnode/releases/download/v$version/libnode_android_arm64.tar.gz" -o "$archive.tmp"
  mv "$archive.tmp" "$archive"
fi
echo "$sha  $archive" | sha256sum -c -
tar -xzf "$archive" -C "$work"
cp "$runtime/LICENSE" "$app/src/main/assets/node-LICENSE.txt"
cp "$runtime/lib/libnode.so" "$libs/"
cp "$bin/../sysroot/usr/lib/aarch64-linux-android/libc++_shared.so" "$libs/"
"$bin/aarch64-linux-android29-clang++" -std=c++20 -O2 -I"$runtime/include/node" scripts/node-main.cc \
  -L"$libs" -Wl,-z,max-page-size=16384 -Wl,-rpath,'$ORIGIN' -Wl,--no-as-needed -lc++_shared -lnode -o "$libs/libnodecli.so"
"$bin/llvm-strip" --strip-unneeded "$libs"/*.so
