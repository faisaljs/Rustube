# Rustube

The [Rust Android preview](native/README.md) lives in `native/` on the `rust-rewrite` branch. It builds independently and installs alongside version 0.3.0. The preview can save public YouTube streams, direct media files and MP3 audio. Support depends on the formats the public player returns.

## Original Android app (0.3.0)

Rustube is an Android media downloader built with Tauri 2, Svelte 5, Rust and Kotlin. The ARM64 build targets Android 10 and newer. Its package ID is `com.ytdl.app`.

## Use the app

1. Paste a public YouTube link or share it to Rustube. Tap **Save video** or **Save MP3** to queue it immediately. Use **Find formats** to choose quality, audio, captions or a thumbnail.
2. For a playlist link, enable **Choose playlist videos**, then select the items to queue. Rustube reads the first 100 playlist entries.
3. Choose **Video** for automatic audio merging, a resolution limit or video only. Choose **Audio** for original audio, MP3 or M4A. Optional captions and thumbnails are saved alongside media when available.
4. Tap **Download**. The foreground service runs one item at a time and publishes completed files to **Downloads/Rustube** via MediaStore. Allow notifications to see progress outside the app. Use the play and share buttons on completed jobs. Removing a history entry keeps the file.
5. Pause keeps temporary data. Resume and retry use yt-dlp continuation when the host supports it. Cancel removes the partial job. Interrupted jobs appear paused on the next launch. Android system download records from 0.1 remain visible.

Rustube prepares Python, yt-dlp and FFmpeg in private storage in the background. The first run can take longer while it unpacks these files. The app reuses format data for the same URL for up to 15 minutes. It prunes expired results and keeps at most 12 entries during lookups and cache writes. Playlist previews bypass this cache. For segmented streams, yt-dlp can download up to four fragments at once.

Only download media you have permission to save. No account, cookies, private videos, DRM or ongoing livestream recording are supported. Sites may refuse extraction. Leave enough free space for temporary streams and a copy of the finished file.

### Bundled components

- [yt-dlp 2026.12.12](https://github.com/yt-dlp/yt-dlp/releases/tag/2026.12.12) in `app/src/main/res/raw/ytdlp`, verified against the upstream SHA-256 list.
- [Node.js 24.20.0 for Android ARM64](https://github.com/lakutata/libnode/releases/tag/v24.20.0) runs JavaScript for yt-dlp, with QuickJS as a fallback. The APK includes the Node.js license.
- [youtubedl-android](https://github.com/JunkFood02/youtubedl-android) library and FFmpeg artifacts version 0.18.1 from Maven Central. These bring Python, QuickJS, FFmpeg and FFprobe. The wrapper declares GPL-3.0. Review bundled licenses and corresponding source requirements before distribution.

## Build

The local build uses Linux x86-64, curl, Python 3, Node 26.14 or newer, Rust 1.100, JDK 17, Android SDK 36, Build Tools 37.0.0 and NDK 29.0.14206865. The Gradle wrapper selects Gradle 9.9.2 and the project uses AGP 9.5.2. Set paths for your machine.

```bash
export ANDROID_HOME="$HOME/Android/Sdk"
export NDK_HOME="$ANDROID_HOME/ndk/29.0.14206865"
export JAVA_HOME=/usr/lib/jvm/java-17-openjdk
rustup target add aarch64-linux-android
npm ci
npm run android:apk
```

The script builds an optimized ARM64 release and signs `Rustube-arm64.apk` with your local Android debug key for personal testing. It verifies the signature and ZIP alignment. If the key is missing, first run `node_modules/.bin/tauri android build --debug --apk --target aarch64 --split-per-abi`. Use a dedicated private release key for distribution.

The APK script runs `bash scripts/prepare-node.sh` to download the ARM64 library, verify the pinned SHA-256 digest and compile `scripts/node-main.cc` with the NDK. It caches the archive in `target/android-node/24.20.0/`. Run that preparation step manually before invoking the Tauri CLI directly, including `node_modules/.bin/tauri android dev`.

To update yt-dlp, replace the raw resource with a verified upstream release, change the verification hash in `scripts/check-engine.py` and bump the unpacked directory version in `MediaRunner.kt`. Check that the interpreter line length still matches `Engine.prepare`.

## Checks

```bash
npm run check
npm run build
(cd src-tauri/gen/android && ./gradlew :app:testArm64DebugUnitTest --tests com.ytdl.app.MediaNamesTest)
# Optional with Playwright and its Chromium browser installed
node scripts/mobile-smoke.cjs
cargo test --locked -p youtube-extract
# Include live YouTube track downloads and the direct media check
cargo test --locked -p youtube-extract -- --include-ignored --nocapture
```

The Rust extractor tests cover the library shared by the desktop app and Rust Android preview. The mobile UI smoke test simulates native commands for 0.3.0. The 0.3.0 build runs `python3 scripts/check-engine.py Rustube-arm64.apk` to verify packaged payloads.

## Code map

- `src/App.svelte` and `src/lib/api.ts` implement the Android UI and bridge. The desktop view lives in `src/Desktop.svelte`.
- `src-tauri/src/android.rs` validates links and forwards structured commands. Android does not use the legacy Rust extractor.
- In `src-tauri/gen/android/app/src/main/java/com/ytdl/app/`, `Engine.kt` configures yt-dlp, `MediaRunner.kt` manages processes and cached formats, `DownloadService.kt` owns the queue and publishing, `MediaNames.kt` handles Unicode filenames and `LibraryPlugin.kt` handles IPC and Android intents. Keep these files, the manifest, resources, Gradle and R8 changes when regenerating Android.
