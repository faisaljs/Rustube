#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
tools="$ANDROID_HOME/build-tools/37.0.0"
ndk_bin="${NDK_HOME:-$ANDROID_HOME/ndk/29.0.14206865}/toolchains/llvm/prebuilt/linux-x86_64/bin"
abis=(arm64-v8a armeabi-v7a x86 x86_64)
declare -A targets=([arm64-v8a]=aarch64-linux-android [armeabi-v7a]=armv7-linux-androideabi [x86]=i686-linux-android [x86_64]=x86_64-linux-android)
out="$PWD/target/apk"
mkdir -p "$out"
if [[ ${1:-all} != all ]]; then
    case "$1" in
        arm64-v8a|armeabi-v7a|x86|x86_64) abis=("$1") ;;
        *) echo "Usage: bash native/build.sh [all|arm64-v8a|armeabi-v7a|x86|x86_64]" >&2; exit 2 ;;
    esac
fi
cargo build --manifest-path ../Cargo.toml -p pack-ffmpeg --release --locked --target-dir ../target
fetch_aar() {
    local aar="$out/$1.aar"
    if [[ ! -f "$aar" ]]; then
        cached=("$HOME"/.gradle/caches/modules-2/files-2.1/io.github.junkfood02.youtubedl-android/"$1"/0.18.1/*/"$1"-0.18.1.aar)
        if [[ -f "${cached[0]}" ]]; then
            cp "${cached[0]}" "$aar"
        else
            curl --fail -LsS --retry 3 https://repo.maven.apache.org/maven2/io/github/junkfood02/youtubedl-android/"$1"/0.18.1/"$1"-0.18.1.aar -o "$aar.tmp"
            mv "$aar.tmp" "$aar"
        fi
    fi
    echo "$2  $aar" | sha256sum -c -
}
fetch_aar ffmpeg 0a87ffa6cf912b0fe76c1a99b9107f543ee2f247935fae2c71f0822eb7bc5f49
fetch_aar library 579b5fb480892b1abc2b218c2089699d52759cc8d7ba256bf876453f0365faef
"$tools/aapt2" compile --dir res -o "$out/icons.zip"
"$tools/aapt2" link -o "$out/base.apk" --manifest AndroidManifest.xml -I "$ANDROID_HOME/platforms/android-36/android.jar" "$out/icons.zip"
key="${RUSTUBE_KEYSTORE:-$HOME/.android/debug.keystore}"
if [[ -n ${RUSTUBE_KEYSTORE:-} ]]; then
    : "${RUSTUBE_KEY_ALIAS:?Missing signing alias}" "${RUSTUBE_STORE_PASSWORD:?Missing store password}" "${RUSTUBE_KEY_PASSWORD:?Missing key password}"
    signing=(--ks-key-alias "$RUSTUBE_KEY_ALIAS" --ks-pass env:RUSTUBE_STORE_PASSWORD --key-pass env:RUSTUBE_KEY_PASSWORD)
else
    signing=(--ks-key-alias androiddebugkey --ks-pass pass:android --key-pass pass:android)
fi
if [[ ! -f "$key" && -z ${RUSTUBE_KEYSTORE:-} ]]; then
    mkdir -p "$(dirname "$key")"
    keytool -genkeypair -keystore "$key" -alias androiddebugkey -keyalg RSA -keysize 2048 -validity 10000 -storepass android -keypass android -dname "CN=Android Debug,O=Android,C=US"
fi
package_apk() {
    local name=$1
    shift
    local dest="$out/Rustube-$name.apk"
    cp "$out/base.apk" "$out/packed.apk"
    (cd "$out" && zip -q packed.apk "$@")
    "$tools/zipalign" -f -P 16 4 "$out/packed.apk" "$out/aligned.apk"
    "$tools/apksigner" sign --ks "$key" "${signing[@]}" --out "$dest" "$out/aligned.apk"
    "$tools/apksigner" verify "$dest"
    "$tools/zipalign" -c -P 16 4 "$dest"
    (cd "$out" && sha256sum "Rustube-$name.apk" > "Rustube-$name.apk.sha256")
    ls -lh "$dest"
}
files=()
for abi in "${abis[@]}"; do
    dir="lib/$abi"
    mkdir -p "$out/$dir"
    if [[ -n ${RUSTUBE_COMPILED_DIR:-} ]]; then
        cp "$RUSTUBE_COMPILED_DIR/$abi/librustube.so" "$out/$dir/"
    else
        artifacts=target
        if [[ "$abi" != arm64-v8a ]]; then artifacts=target/cross; fi
        bash cargo-android.sh "$abi" --target-dir "$artifacts" --locked -j "${CARGO_BUILD_JOBS:-3}"
        cp "$artifacts/${targets[$abi]}/release/librustube.so" "$out/$dir/"
    fi
    triple="${targets[$abi]/armv7-/arm-}"
    cp "$ndk_bin/../sysroot/usr/lib/$triple/libc++_shared.so" "$out/$dir/"
    "$ndk_bin/llvm-strip" --strip-unneeded "$out/$dir/libc++_shared.so"
    ../target/release/pack-ffmpeg "$out" "$abi"
    parts=("$dir/librustube.so" "$dir/libffmpeg.so" "$dir/libffmpeg.zip.so" "$dir/libc++_shared.so")
    package_apk "$abi" "${parts[@]}"
    files+=("${parts[@]}")
done
if [[ ${#abis[@]} == 4 ]]; then package_apk universal "${files[@]}"; fi
