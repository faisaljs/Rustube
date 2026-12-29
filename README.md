# Rustube

Rustube downloads public YouTube videos, Shorts and playlists on Android 10 and newer with OpenGL ES 3.0. The interface, YouTube extractor, queue and Android integration are written in Rust. FFmpeg joins video and audio tracks and converts audio to MP3.

## Download from YouTube

1. Share a YouTube video, Short or playlist to Rustube, or tap **Paste**. A new share opens the Download screen even if Rustube is already running. You can paste up to 50 video links and one playlist together.
2. For a playlist, tap **Preview playlist**. Review the titles and tap rows to change your selection. Use **Select none** to start with an empty selection. On a watch link that includes a list, choose **Choose from playlist** to see the list, or download just the linked video.
3. Choose **Video** and pick Best, 1080p, 720p or 480p. Each resolution is an upper limit. **Audio** offers MP3 conversion and M4A when the original MP4 audio track is available. The choice applies to the whole batch.
4. Tap **Download**. Rustube works through the queue one video at a time and downloads separate audio and video tracks in parallel. Keep the app open until it finishes. Files go to **Downloads/Rustube**.

**Hold** lets the current download finish and pauses the waiting jobs. Tap **×** to cancel a job, or use the trash icon and confirm **Clear queue** to remove waiting items. After an interruption, tap **Start** to restart pending files from the beginning.

## Library and settings

**Library** shows up to 100 recent files. Search by filename, filter by media type or sort by name, size or date. Tap a file to open it. The **…** menu shows the full name and lets you share or hide the file. You have eight seconds to undo a hide.

In **Settings**, choose the default format, resume interrupted queues automatically, skip previously saved links in the same format, disable history, clear your library or reduce motion. Held queues stay paused. Duplicate detection uses the source and format recorded for new downloads in the library. Hiding a file or clearing history keeps the file on your device.

## Link support

Rustube accepts YouTube watch, Shorts, embed, youtu.be and public playlist links, as well as individual video IDs. Previews include up to 500 unique public videos. A partial preview is marked if the list is longer or a later page cannot load. Ongoing live broadcasts, private videos and content requiring sign-in are unsupported. Availability depends on the public streams YouTube returns. Only download material you have permission to save.

## Install and update

The public package is `io.github.faisaljs.rustube`. It installs alongside the older `com.ytdl.rustube.preview` app. Each app has its own history and queue. Existing files remain in Downloads/Rustube.

- **GitHub** — Download the universal APK or the build for your processor from [Releases](https://github.com/faisaljs/Rustube/releases). From version 1.1.0, signed builds automatically check GitHub daily while Rustube is open and download a newer stable universal APK over the current network. Rustube verifies the file digest, package name, version and release certificate before opening Android’s installer when idle. Android may ask you to allow installs from Rustube and confirm the update. If you postpone installation, use **Install Rustube** in the app. Turn off **Automatic updates** in Settings to opt out.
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
