#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
export NDK_HOME="${NDK_HOME:-$ANDROID_HOME/ndk/29.0.14206865}"
bin="$NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin"
case "$1" in
  arm64-v8a) target=aarch64-linux-android ;;
  armeabi-v7a) target=armv7-linux-androideabi ;;
  x86) target=i686-linux-android ;;
  x86_64) target=x86_64-linux-android ;;
  *) exit 2 ;;
esac
shift
cc="${target/armv7-/armv7a-}29-clang"
suffix=${target//-/_}
export "CC_$suffix=$bin/$cc" "CXX_$suffix=$bin/$cc++" "AR_$suffix=$bin/llvm-ar"
export "CARGO_TARGET_${suffix^^}_LINKER=$bin/$cc"
export "CARGO_TARGET_${suffix^^}_RUSTFLAGS=-C link-arg=-Wl,-z,max-page-size=16384"
export PATH="$bin:$PATH"
export BINDGEN_EXTRA_CLANG_ARGS="--sysroot=$bin/../sysroot --target=${cc%-clang}"
cargo build --release --target "$target" "$@"
