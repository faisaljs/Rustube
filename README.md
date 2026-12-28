# Rustube

Rustube downloads public YouTube videos and Shorts on Android 10 and newer with OpenGL ES 3.0. The interface, YouTube extractor, queue and Android integration are written in Rust. FFmpeg joins video and audio tracks and converts audio to MP3.

## Download from YouTube

1. Share a video or Short from YouTube to Rustube, or paste up to 50 links separated by spaces or newlines. Rustube recognizes links to the same video even when their timestamps or sharing parameters differ.
2. Choose **Best** for the highest available resolution, **720p** for up to 720p, or **MP3** for audio. The choice applies to every video in the batch.
3. Tap **Download**. Rustube processes one video at a time and downloads separate video and audio tracks in parallel when needed.
4. Tap a file under **Downloads** to open it. Files are saved in **Downloads/Rustube**.

**Hold** lets the active transfer finish and pauses waiting jobs. Tap the **×** beside a job to cancel it or remove a waiting link. Tap the trash icon and confirm **Clear queue** to remove all waiting links. Keep Rustube open while downloading. If Android closes it, tap **Start** after relaunch. Interrupted files restart from the beginning. Pending URLs and recent file details are stored in private app storage.

## Manage downloads

Use **All** to see the last 100 files or filter by **Videos** or **Audio**. The sort menu beside **Downloads** lets you order files by newest, name or largest first. Tap **…** beside a file to see its full name and share it through Android. **Hide from list** keeps the saved file on your device. You have eight seconds to tap **Undo**.

## Link support

Rustube accepts YouTube watch, Shorts, embed and youtu.be links, as well as individual video IDs. A watch link with a playlist saves only the selected video. Playlist downloads, ongoing live broadcasts, private videos and videos requiring sign-in are unsupported. Availability depends on the public streams YouTube returns. Only download material you have permission to save.

## Install and update

The public package is `io.github.faisaljs.rustube`. It installs alongside the older `com.ytdl.rustube.preview` app. Each app has its own history and queue. Existing files remain in Downloads/Rustube.

- **GitHub** — Download the universal APK or the build for your processor from [Releases](https://github.com/faisaljs/Rustube/releases). Tap **?** and **Check GitHub for updates** to check the latest stable release. When a newer version is available, tap the release button to open GitHub and choose the APK.
- **F-Droid** — The F-Droid build relies on the F-Droid client for updates. The listing is pending submission. F-Droid signs its own build. Android requires a matching signer for an in-place update, so use the same channel for subsequent installs.

Read the [privacy notice](PRIVACY.md) and [third-party licenses](THIRD_PARTY.md). Rustube is an independent project and is not affiliated with YouTube or Google.

## Build on Linux x86-64

Install Rust 1.100 or newer through rustup, JDK 17, Android SDK command-line tools, Bash, Python 3, curl, zip, xz, GNU Make, pkg-config and a C/C++ build toolchain with CMake. Set `ANDROID_HOME` to the SDK directory and put `sdkmanager` on your PATH.

```sh
sdkmanager "platform-tools" "platforms;android-36" "build-tools;37.0.0" "ndk;29.0.14206865"
rustup target add aarch64-linux-android armv7-linux-androideabi i686-linux-android x86_64-linux-android
cargo fmt --all -- --check
cargo test --workspace --locked
bash native/build.sh all debug
```

Find debug APKs under `native/target/debug/`. The debug package has a separate `.debug` suffix. To build one architecture, replace `all` with `arm64-v8a`, `armeabi-v7a`, `x86` or `x86_64`. Run `cargo test --workspace --locked -- --include-ignored` to include the live YouTube sample.

The app uses egui and Android NativeActivity. YouTube extraction lives in `crates/youtube-extract/`. [The media build](native/build-media.sh) verifies both source archives and cross-compiles FFmpeg with LAME for local files. It caches the helper by architecture, build script and NDK version. No Python, yt-dlp or JavaScript runtime is packaged.

See the [release guide](RELEASING.md) for production signing and [F-Droid instructions](fdroid/README.md) for the unsigned source build.
