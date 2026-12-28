#!/usr/bin/env bash
# Build a standalone Android PIE. Only local track joining and MP3 export are enabled.
set -euo pipefail
cd "$(dirname "$0")"
export LC_ALL=C SOURCE_DATE_EPOCH=1704067200
cache="$PWD/target"
mkdir -p "$cache"
ffmpeg=ffmpeg-8.1.4
lame=lame-3.100
fetch_source() {
    local path="$cache/$1" url="$2" checksum="$3"
    if [[ ! -f "$path" ]]; then
        curl -fLsS --proto '=https' --retry 3 "$url" -o "$path.part"
        echo "$checksum  $path.part" | sha256sum -c -
        mv "$path.part" "$path"
    fi
    echo "$checksum  $path" | sha256sum -c -
}
fetch_source "$ffmpeg.tar.xz" "https://ffmpeg.org/releases/$ffmpeg.tar.xz" 8155bdaf6640bfcec206d543a152832d1737a225eb64edf7d9e4f912f0f04bac
fetch_source "$lame.tar.gz" "https://deb.debian.org/debian/pool/main/l/lame/lame_3.100.orig.tar.gz" ddfe36cab873794038ae2c1210557ad34857a4b6bdc515785d1da9e175b1da1e
abi=${1:?Expected an Android ABI}
case "$abi" in
    arm64-v8a) arch=aarch64; host=aarch64-linux-android ;;
    armeabi-v7a) arch=arm; host=armv7a-linux-androideabi ;;
    x86) arch=x86; host=i686-linux-android ;;
    x86_64) arch=x86_64; host=x86_64-linux-android ;;
    *) echo "Unknown ABI $abi" >&2; exit 2 ;;
esac
ndk="${NDK_HOME:-$ANDROID_HOME/ndk/29.0.14206865}"
bin="$ndk/toolchains/llvm/prebuilt/linux-x86_64/bin"
work="$cache/media/$abi"
jobs=${CARGO_BUILD_JOBS:-3}
key=$(sha256sum build-media.sh "$ndk/source.properties" | sha256sum | cut -d' ' -f1)
if [[ -s "$work/libffmpeg.so" && -f "$work/build-id" && $(cat "$work/build-id") == "$key" ]]; then
    exit 0
fi
mkdir -p "$work"
build=$(mktemp -d "$work/build.XXXXXXXX")
cd "$build"
tar -xf "$cache/$ffmpeg.tar.xz"
tar -xf "$cache/$lame.tar.gz"
export CC="$bin/${host}29-clang" CXX="$bin/${host}29-clang++"
export AR="$bin/llvm-ar" RANLIB="$bin/llvm-ranlib" NM="$bin/llvm-nm" STRIP="$bin/llvm-strip"
export CFLAGS="-Os -fPIC -ffunction-sections -fdata-sections -ffile-prefix-map=$build=."
export LDFLAGS="-Wl,-z,max-page-size=16384 -Wl,--gc-sections"
prefix="$build/install"
cd "$build/$lame"
./configure --host="$host" --prefix="$prefix" --disable-shared --enable-static \
    --disable-frontend --disable-decoder --disable-asm --with-pic
make -j"$jobs" -C libmp3lame
mkdir -p "$prefix/lib" "$prefix/include/lame"
cp libmp3lame/.libs/libmp3lame.a "$prefix/lib/"
cp include/lame.h "$prefix/include/lame/"
cd "$build/$ffmpeg"
./configure --target-os=android --arch="$arch" --enable-cross-compile \
    --cc="$CC" --cxx="$CXX" --ar="$AR" --ranlib="$RANLIB" --nm="$NM" --strip="$STRIP" \
    --sysroot="$bin/../sysroot" --enable-pic --enable-small --disable-debug \
    --extra-cflags="-I$prefix/include" --extra-ldflags="-L$prefix/lib -pie" \
    --disable-doc --disable-ffplay --disable-ffprobe --disable-network --disable-autodetect \
    --disable-everything --disable-x86asm --disable-avdevice --disable-swscale \
    --enable-ffmpeg --enable-protocol=file,pipe --enable-libmp3lame --enable-encoder=libmp3lame \
    --enable-decoder=aac,opus,vorbis,mp3 --enable-demuxer=mov,matroska \
    --enable-muxer=mp4,matroska,mp3 --enable-parser=aac,opus,vorbis,h264,hevc,av1,vp9 \
    --enable-filter=aresample,aformat,anull,atrim --enable-bsf=aac_adtstoasc,extract_extradata
make -j"$jobs" ffmpeg
"$STRIP" -o "$work/libffmpeg.so" ffmpeg
cp COPYING.LGPLv2.1 "$work/FFmpeg-LICENSE.txt"
cp "$build/$lame/COPYING" "$work/LAME-LICENSE.txt"
echo "$key" > "$work/build-id"
cd "$work"
rm -rf -- "$build"
