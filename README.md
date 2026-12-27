# Rustube

Rustube is a native Android downloader for Android 10 and newer with OpenGL ES 3.0. The interface, Android integration, YouTube extractor, download queue and history are written in Rust. FFmpeg merges separate tracks and converts audio to MP3.

## Use Rustube

Share a public YouTube link to Rustube or paste a link in the app. Choose the best available video, a 720p limit or MP3. Direct HTTPS media links also work. Completed files appear in **Downloads/Rustube**.

This alpha supports individual videos with usable public streams. Availability varies by video. Playlists, sign-in and persistent background downloads are unsupported. Keep Rustube open during downloads. If sharing into an open app misses the link, use Paste.

The Android package is `com.ytdl.rustube.preview` so this build can update earlier alphas signed with the same key. The [previous app](https://github.com/faisaljs/Rustube/tree/v0.3.0) installs separately.

## Build on Linux x86-64

Install Rust 1.100 or newer through rustup, JDK 17, Android SDK command-line tools, Bash, curl, zip, binutils and a C/C++ build toolchain with CMake. Set `ANDROID_HOME` to the SDK directory and put `sdkmanager` on your PATH.

```sh
sdkmanager "platform-tools" "platforms;android-36" "build-tools;37.0.0" "ndk;29.0.14206865"
rustup target add aarch64-linux-android armv7-linux-androideabi i686-linux-android x86_64-linux-android
cargo fmt --all -- --check
cargo test --workspace --locked
bash native/build.sh all
```

Find the four architecture APKs, universal APK and SHA-256 files in `native/target/apk/`. For one architecture, replace `all` with `arm64-v8a`, `armeabi-v7a`, `x86` or `x86_64`. To install the universal build on a connected device, run `adb install -r native/target/apk/Rustube-universal.apk`.

The app in `native/` uses egui and Android NativeActivity. The extractor lives in `crates/youtube-extract/`. The build verifies two [youtubedl-android](https://github.com/JunkFood02/youtubedl-android) 0.18.1 archives from Maven Central. The Rust tool in `tools/pack-ffmpeg/` selects FFmpeg and the shared libraries it needs. The APK contains no yt-dlp, Python or JavaScript runtime.

## Actions and signing

[The Android workflow](.github/workflows/rustube.yml) runs on pull requests to main, pushes to main, manual dispatch and tags starting with `v`. Four parallel jobs compile the app. One packaging job signs and verifies all five APKs and uploads the **Rustube-Android** artifact.

Local builds use the Android debug keystore by default. CI test builds use a temporary debug key, so separate runs may have different signatures. For local release builds, set `RUSTUBE_KEYSTORE` to the keystore path and export `RUSTUBE_KEY_ALIAS`, `RUSTUBE_STORE_PASSWORD` and `RUSTUBE_KEY_PASSWORD`.

For tagged releases, configure those three alias and password values as GitHub Actions secrets and store the base64-encoded keystore in `RUSTUBE_KEYSTORE_BASE64`. Tag pushes require these secrets. The workflow publishes the signed APKs and checksums to GitHub Releases and marks tags containing a hyphen as prereleases.
