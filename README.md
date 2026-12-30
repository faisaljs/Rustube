# Rustube

Rustube downloads public YouTube videos, Shorts and playlists on Android 10 and newer. The egui interface uses Vulkan through wgpu when available and falls back to OpenGL ES 3.0. The interface, YouTube extractor, download engine and queue are written in Rust. A small Java bridge connects them to Android activity, foreground service and notification callbacks. FFmpeg joins video and audio tracks and converts audio to MP3.

## Download from YouTube

1. Share a YouTube video, Short or playlist to Rustube, or tap **Paste**. A new share opens Home even if Rustube is already running. You can paste up to 50 video links and one playlist together.
2. For a playlist, tap **Preview playlist**. For a YouTube Mix, tap **Preview Mix**. Review the titles and tap rows to change your selection. Use **Select none** to start with an empty selection. On a watch link that includes a list, choose **Choose from playlist** to see the list, or download just the linked video.
3. Choose **Video** and pick Best, 1080p, 720p or 480p. Each resolution is an upper limit. **Audio** offers MP3 conversion and M4A when the original MP4 audio track is available. The choice applies to the whole batch.
4. Tap **Download**. Rustube works through the queue one video at a time and downloads separate audio and video tracks in parallel. You can switch apps or turn off the screen. Share more links and tap **Add to queue** while a download is running. Files go to **Downloads/Rustube**.

Open **Queue** to follow progress and manage waiting links. Tap the up arrow to move a waiting link to the front. **Hold** lets the current download finish and pauses the waiting jobs. Tap **×** to cancel a job, or use the trash icon and confirm **Clear queue** to remove waiting items. If a video fails, the next job starts. Failed entries keep their error and format until you tap **Retry**, **Retry all** or **Dismiss**.

Allow notifications to follow progress, cancel the active job, or hold and resume waiting jobs. Tap the notification to open Rustube. In **Settings → Notifications**, switch off **Queue results** to silence the final summary or open Android notification settings to change access. Downloads work with notifications disabled.

After a force stop, reboot or [Android background time limit](https://developer.android.com/develop/background-work/services/fgs/timeout), reopen Rustube and tap **Start** in Queue. Interrupted files restart from the beginning. **Resume queue** restarts interrupted work on launch unless you chose Hold.

For a single video, Home previews its title, creator and duration. Tap the preview for a larger cover and track details. The size estimate uses the selected stream lengths when YouTube supplies them. A converted or merged file can differ in size. Disable automatic previews in **Settings → Downloads → Video preview**.

In Queue, swipe a waiting item right to move it to the front or left to reveal **Remove**. The same actions are available as buttons. Percentages use transferred bytes when a total is known. The time estimate uses the average speed since the transfer started. Joining, conversion and saving appear as separate stages.

## Library and settings

**Library** shows up to 100 recent files. Switch between grid and list, search by filename, filter by media type or sort by name, size or date. Tap a file to open it. Use **…** for more options.

- **Favorite** adds a star. Tap the star on Home to see favorites.
- **Use link** brings a saved link and its format back to Home when the input is empty.
- **Get YouTube cover** fetches artwork for an entry with a saved source. For older files, copy the YouTube video link and tap **Paste YouTube cover link**. Rustube can also show a frame from a local video. A graphic appears when no preview is available.
- **Share** passes the file to another app. **Hide from list** removes the entry and keeps the file on your device. You have eight seconds to undo a hide.

In **Settings**, choose the default format, resume interrupted queues, skip saved links in the same format, reduce motion or control automatic cover downloads. You can open directly in Library, turn off recent files on Home or disable history. Choose System, Dark, OLED or Light under **Appearance**. Under **Motion & effects**, choose an animation intensity, replay or disable the launch animation, or turn off glass. Battery saver limits motion and uses a solid dock. Android power saving also enables this fallback. Opening a shared link skips the intro. Held queues stay paused. Clearing history removes favorites, saved links and cached covers. Downloaded files remain in Downloads/Rustube.

## Link support

Rustube accepts YouTube watch, Shorts, embed, youtu.be and public playlist links, as well as individual video IDs. Fixed playlist previews include up to 500 unique public videos. A YouTube Mix is a changing list. Rustube shows the current public batch from the watch page, which may differ from the selection in a signed-in YouTube account. For a watch link with a Mix, use **Choose from Mix**. A partial preview is marked if the list is longer or a later page cannot load. Ongoing live broadcasts, private videos and content requiring sign-in are unsupported. Availability depends on the public streams YouTube returns. Only download material you have permission to save.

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

Find debug APKs under `native/target/debug/`. The debug package has a separate `.debug` suffix and saves media to **Downloads/Rustube-debug**. To build one architecture, replace `all` with `arm64-v8a`, `armeabi-v7a`, `x86` or `x86_64`. Run `cargo test --workspace --locked -- --include-ignored` to include the live YouTube sample.

The app uses egui and Android NativeActivity. The floating dock samples a reduced-resolution rendering of the underlying egui content. The WGSL effect is confined to the dock and can fall back to a solid surface on slow frames. Wide layouts use a side rail. YouTube extraction lives in `crates/youtube-extract/`. [The media build](native/build-media.sh) verifies both source archives and cross-compiles FFmpeg with LAME for local files. It caches the helper by architecture, build script and NDK version. No Python, yt-dlp or JavaScript runtime is packaged.

See the [release guide](RELEASING.md) for production signing and [F-Droid instructions](fdroid/README.md) for the unsigned source build.
