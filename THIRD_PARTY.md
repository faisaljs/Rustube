# Rustube third-party software

Rustube's own code is MIT licensed. The application runs a separate FFmpeg
command line program with the LAME MP3 encoder. These components retain their
own licenses. FFmpeg, LAME and YouTube do not endorse Rustube.

- [FFmpeg 8.1.4](https://ffmpeg.org/releases/ffmpeg-8.1.4.tar.xz) is built
  under LGPL 2.1 or later with GPL and nonfree features disabled.
- [LAME 3.100](https://deb.debian.org/debian/pool/main/l/lame/lame_3.100.orig.tar.gz)
  supplies libmp3lame. See the included LAME license and upstream COPYING.

Both unmodified source archives accompany GitHub releases. The APK includes
the upstream licenses under assets. Run `bash native/build-media.sh arm64-v8a`
from the corresponding Rustube source tag to rebuild the helper. The script
pins the archives by SHA-256 and provides all compilation and linking flags.
To build a modified version, change the source path and digest in that script
and rebuild the application. You may modify and reverse engineer the LGPL
components for debugging your modifications.

Rust dependencies are identified in Cargo.lock. Android supplies the system
fonts. The APK contains Rust dependency notices in assets/Rust-dependencies.txt.
