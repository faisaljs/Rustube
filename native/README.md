# Rustube Preview

This directory is a standalone Android project. The preview installs as `com.ytdl.rustube.preview` alongside the original Rustube app. The minimum is Android 10 (API 29) and the UI needs OpenGL ES 3.0.

## Try the preview

1. Copy a public YouTube or HTTPS media link and tap **Paste**. Sharing plain text to Rustube Preview also works on a fresh launch. If Android reuses the current activity and the link does not appear, use **Paste**.
2. Pick **Best video** or **720p** for YouTube, **Original** for a direct file, or **MP3** for audio. The 720p option caps the height at 720 pixels. Tap **Download**. You can queue more links or cancel the active transfer.
3. Find the result in **Downloads/Rustube**. **Open** sends the file to a compatible player on the device.

The queue runs while the app process is alive. Keep it open during transfers. Completed file references persist in private storage for the last 100 items. The queue does not yet survive process death.

YouTube support is experimental. The Rust extractor reads the anonymous watch session and requests the available streams. It downloads audio and video concurrently, checks the byte ranges and retries interrupted requests. FFmpeg joins compatible MP4 tracks without re-encoding, uses MKV for mixed formats and converts audio to MP3. Sign-in requests, ongoing live streams, protected tracks and responses without usable URLs are unsupported. If a link fails, **Open in Rustube 0.3** sends it to the separately installed original app when you tap the button.

The extractor checks run with `cargo test --locked -p youtube-extract` from the repository root. Append `-- --include-ignored --nocapture` to download the short public test clips and verify the YouTube tracks across multiple HTTP requests.

## Build on Linux x86-64

Use Rust 1.100 or newer, JDK 17, Python 3, curl, zip, GNU binutils, Android command line tools and the SDK packages below. From the repository root, run

```bash
export ANDROID_HOME="$HOME/Android/Sdk"
export NDK_HOME="$ANDROID_HOME/ndk/29.0.14206865"
sdkmanager "platforms;android-36" "build-tools;37.0.0" "ndk;29.0.14206865"
rustup target add aarch64-linux-android armv7-linux-androideabi i686-linux-android x86_64-linux-android
bash native/build.sh all
```

For one device, replace `all` with `arm64-v8a`, `armeabi-v7a`, `x86` or `x86_64`. The script signs each APK with the Android debug key, creating it if missing. Outputs and SHA-256 files are in `native/target/apk/`. Use the same key for in-place updates. GitHub runners generate temporary keys.

## How it works

- `src/lib.rs` starts NativeActivity, manages the queue and stores history. `src/ui.rs` draws the interface with egui and OpenGL. The banner is rendered from `public/flight.svg`.
- `src/android.rs` calls Android APIs through JNI for the clipboard, intents and MediaStore. The default APK contains no app DEX files.
- `src/engine.rs` uses Tokio, reqwest and the workspace's Rust extractor. Files are staged privately and published after a complete copy. FFmpeg joins tracks and encodes MP3.
- `pack-ffmpeg.py` is a build tool. It reads pinned Maven artifacts, follows FFmpeg's ELF dependencies and packages only the required binaries. Python and yt-dlp are absent from the preview APK. FFmpeg and its libraries retain their own licenses.
- `RUSTUBE_EXPERIMENTAL_SABR=1` enables an optional [innertube-rs](https://github.com/moderntube/innertube-rs) integration that requires libclang on the build host and embeds QuickJS. On the Redmi 8 the test clip failed during player initialization. This option is disabled by default.
