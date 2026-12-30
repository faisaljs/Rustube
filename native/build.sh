#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
export LC_ALL=C TZ=UTC
tools="$ANDROID_HOME/build-tools/${RUSTUBE_BUILD_TOOLS:-37.0.0}"
abis=(arm64-v8a armeabi-v7a x86 x86_64)
declare -A targets=([arm64-v8a]=aarch64-linux-android [armeabi-v7a]=armv7-linux-androideabi [x86]=i686-linux-android [x86_64]=x86_64-linux-android)
if [[ ${1:-all} != all ]]; then
    case "$1" in
        arm64-v8a|armeabi-v7a|x86|x86_64) abis=("$1") ;;
        *) echo "Usage: bash native/build.sh ABI|all [debug|release|fdroid]" >&2; exit 2 ;;
    esac
fi
mode=${2:-debug}
features=()
identity=()
case "$mode" in
    release)
        : "${RUSTUBE_KEYSTORE:?Set the release keystore}" "${RUSTUBE_KEY_ALIAS:?Missing signing alias}"
        : "${RUSTUBE_STORE_PASSWORD:?Missing store password}" "${RUSTUBE_KEY_PASSWORD:?Missing key password}"
        key=$RUSTUBE_KEYSTORE
        [[ -s "$key" && "$RUSTUBE_KEY_ALIAS" != androiddebugkey ]] || { echo "A release signing key is required" >&2; exit 1; }
        signing=(--ks-key-alias "$RUSTUBE_KEY_ALIAS" --ks-pass env:RUSTUBE_STORE_PASSWORD --key-pass env:RUSTUBE_KEY_PASSWORD)
        ;;
    debug)
        identity=(--rename-manifest-package io.github.faisaljs.rustube.debug --rename-resources-package io.github.faisaljs.rustube.debug)
        key="$HOME/.android/debug.keystore"
        if [[ ! -f "$key" ]]; then
            mkdir -p "$(dirname "$key")"
            keytool -genkeypair -keystore "$key" -alias androiddebugkey -keyalg RSA -keysize 2048 -validity 10000 -storepass android -keypass android -dname "CN=Android Debug,O=Android,C=US"
        fi
        signing=(--ks-key-alias androiddebugkey --ks-pass pass:android --key-pass pass:android)
        ;;
    fdroid)
        [[ ${1:-all} == all && -z ${RUSTUBE_COMPILED_DIR:-} ]] || { echo "F-Droid needs a full source build" >&2; exit 1; }
        features=(--no-default-features)
        ;;
    *) echo "Unknown build mode" >&2; exit 2 ;;
esac
version=$(sed -n 's/^version = "\(.*\)"/\1/p' ../Cargo.toml)
[[ -n "$version" && $(grep -Fc "android:versionName=\"$version\"" AndroidManifest.xml) == 1 ]] || { echo "Manifest and Cargo versions differ" >&2; exit 1; }
out="$PWD/target/$mode"
mkdir -p "$out/assets"
"$tools/aapt2" compile --dir res -o "$out/icons.zip"
manifest=AndroidManifest.xml
if [[ "$mode" == release ]]; then
    manifest="$out/AndroidManifest.xml"
    sed '/android.permission.INTERNET/a\    <uses-permission android:name="android.permission.REQUEST_INSTALL_PACKAGES"/>' AndroidManifest.xml > "$manifest"
elif [[ "$mode" == debug ]]; then
    manifest="$out/AndroidManifest.xml"
    sed -e 's/<application /<application android:debuggable="true" /' \
        -e 's/android:label="Rustube"/android:label="Rustube Test"/' AndroidManifest.xml > "$manifest"
fi
"$tools/aapt2" link -o "$out/base.apk" --manifest "$manifest" "${identity[@]}" -I "$ANDROID_HOME/platforms/android-36/android.jar" "$out/icons.zip"
# Compile just the Android lifecycle bridge. No Gradle or third-party Java libraries.
platform="$ANDROID_HOME/platforms/android-36/android.jar"
classes=$(mktemp -d "$out/classes.XXXXXX")
trap 'rm -rf "$classes"' EXIT
javac -encoding UTF-8 -g:none -source 8 -target 8 -bootclasspath "$platform" -d "$classes" java/*.java
"$tools/d8" --release --min-api 29 --lib "$platform" --output "$out" "$classes"/io/github/faisaljs/rustube/*.class
cp ../LICENSE "$out/assets/Rustube-LICENSE.txt"
cp ../THIRD_PARTY.md "$out/assets/"
python3 licenses.py "${features[@]}" > "$out/assets/Rust-dependencies.txt"
package_apk() {
    local name=$1
    shift
    local dest="$out/Rustube-$name.apk"
    cp "$out/base.apk" "$out/packed.apk"
    (cd "$out" && touch -t 202401010000.00 classes.dex assets/* "$@" && zip -Xq packed.apk classes.dex assets/* "$@")
    "$tools/zipalign" -f -P 16 4 "$out/packed.apk" "$out/aligned.apk"
    if [[ "$mode" == fdroid ]]; then
        mv "$out/aligned.apk" "$dest"
    else
        "$tools/apksigner" sign --v4-signing-enabled false --ks "$key" "${signing[@]}" --out "$out/signed.apk" "$out/aligned.apk"
        "$tools/apksigner" verify "$out/signed.apk"
        if [[ "$mode" == release ]]; then
            cert=$("$tools/apksigner" verify --print-certs "$out/signed.apk" | sed -n 's/^.*Signer.* certificate SHA-256 digest: //p' | sort -u)
            [[ "$cert" == "$(cat release-cert.sha256)" ]] || { echo "Unexpected release signer" >&2; exit 1; }
        fi
        mv "$out/signed.apk" "$dest"
    fi
    "$tools/zipalign" -c -P 16 4 "$dest"
    (cd "$out" && sha256sum "Rustube-$name.apk" > "Rustube-$name.apk.sha256")
    ls -lh "$dest"
}
files=()
for abi in "${abis[@]}"; do
    dir="lib/$abi"
    mkdir -p "$out/$dir"
    if [[ -n ${RUSTUBE_COMPILED_DIR:-} ]]; then
        media="$RUSTUBE_COMPILED_DIR/$abi"
        cp "$media/librustube.so" "$out/$dir/"
    else
        artifacts=target
        if [[ "$abi" != arm64-v8a ]]; then artifacts=target/cross; fi
        bash cargo-android.sh "$abi" --target-dir "$artifacts" --locked -j "${CARGO_BUILD_JOBS:-3}" "${features[@]}"
        cp "$artifacts/${targets[$abi]}/release/librustube.so" "$out/$dir/"
        bash build-media.sh "$abi"
        media="$PWD/target/media/$abi"
    fi
    cp "$media/libffmpeg.so" "$out/$dir/"
    cp "$media/FFmpeg-LICENSE.txt" "$media/LAME-LICENSE.txt" "$out/assets/"
    parts=("$dir/librustube.so" "$dir/libffmpeg.so")
    if [[ "$mode" != fdroid ]]; then package_apk "$abi" "${parts[@]}"; fi
    files+=("${parts[@]}")
done
if [[ ${#abis[@]} == 4 ]]; then package_apk universal "${files[@]}"; fi
