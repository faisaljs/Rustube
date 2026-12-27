# Rustube

Rustube is a single-screen social media downloader for Android 10 and newer with OpenGL ES 3.0. The app, extractors, queue and Android integration are written in Rust. FFmpeg is the native helper for combining tracks, remuxing streams and creating MP3s.

## Download media

1. Share a public post to Rustube or paste up to 50 links separated by spaces or newlines. Rustube removes duplicate links in the batch.
2. Choose **Original** for photos, videos and audio or **MP3** for audio extraction. A single YouTube link offers **Best**, **720p** and **MP3**.
3. Tap **Download**. Rustube processes links one at a time. For supported galleries, it saves up to 50 attachments per post. MP3 skips photo attachments.
4. Tap a file under **Downloads** to open it. Files are saved in **Downloads/Rustube**.

**Hold** lets the active transfer finish and pauses waiting jobs. Tap the **×** beside a job to cancel it or remove a waiting link. Tap the trash icon and confirm **Clear queue** to remove all waiting links. Keep Rustube open while downloading. If Android closes it, tap **Start** after relaunch. Interrupted files restart from the beginning. Pending URLs and recent file details are stored in private app storage.

## Manage downloads

Filter the last 100 files by **Videos**, **Audio** or **Photos**. The sort menu beside **Downloads** lets you order files by newest, name or largest first. Tap **…** beside a file to see its full name and share it through Android. **Hide from list** keeps the saved file on your device. You have eight seconds to tap **Undo**.

## Link support

- Tested on an Android device with individual public YouTube videos, Bluesky photos, Mastodon photos, Telegram channel photos and direct HTTPS media links.
- Other supported formats include public post metadata, HTML video and audio, photo galleries and finite unencrypted HLS streams with separate segments. The extractors include handlers for Instagram, Threads, TikTok, Facebook, X, Reddit, Vimeo and Dailymotion. Pinterest and Tumblr use page metadata. Site coverage varies by post and region.
- Sites may require authentication, restrict a region or omit public media. Rustube has no sign-in, private feeds, live recording or decryption support. Only download material you have permission to save.

The Android package remains `com.ytdl.rustube.preview` so earlier alphas can be updated with the same signing key. The [previous app](https://github.com/faisaljs/Rustube/tree/v0.3.0) installs separately.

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

The app in `native/` uses egui and Android NativeActivity. YouTube extraction lives in `crates/youtube-extract/`. Other public posts, attachment selection and HLS processing live in `crates/social-extract/`. Run `cargo test --workspace --locked -- --include-ignored` for live sample checks. Run `cargo run -p social-extract --example inspect -- URL` to inspect post metadata without saving files. The build verifies two [youtubedl-android](https://github.com/JunkFood02/youtubedl-android) 0.18.1 archives from Maven Central. The Rust tool in `tools/pack-ffmpeg/` selects FFmpeg and the shared libraries it needs. The APK contains no yt-dlp, Python or JavaScript runtime.

## Actions and signing

[The Android workflow](.github/workflows/rustube.yml) runs on pull requests to main, pushes to main, manual dispatch and tags starting with `v`. Four parallel jobs compile the app. One packaging job signs and verifies all five APKs and uploads the **Rustube-Android** artifact.

Local builds use the Android debug keystore by default. CI test builds use a temporary debug key, so separate runs may have different signatures. For local release builds, set `RUSTUBE_KEYSTORE` to the keystore path and export `RUSTUBE_KEY_ALIAS`, `RUSTUBE_STORE_PASSWORD` and `RUSTUBE_KEY_PASSWORD`.

For tagged releases, optionally configure those three alias and password values as GitHub Actions secrets and store the base64-encoded keystore in `RUSTUBE_KEYSTORE_BASE64`. When they are absent, the workflow signs with its temporary CI debug key. The workflow publishes the signed APKs and checksums to GitHub Releases and marks tags containing a hyphen as prereleases.
