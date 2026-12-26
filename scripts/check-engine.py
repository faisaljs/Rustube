"""Make sure the ARM64 release includes our pinned engine and unpackable runtimes."""
from hashlib import sha256
from io import BytesIO
from sys import argv
from zipfile import ZipFile

expected = '64dc23fcd1838b1c085d20b4e60c63add7d8847f93348f58f28dc91ddf9a07cf'
with ZipFile(argv[1]) as apk:
    assert apk.testzip() is None
    for binary in ['libnode.so', 'libnodecli.so', 'libc++_shared.so', 'libpython.so', 'libqjs.so', 'libffmpeg.so', 'libffprobe.so', 'libytdl_lib.so']:
        assert apk.read('lib/arm64-v8a/' + binary).startswith(b'\x7fELF'), binary
    for package in ['libffmpeg.zip.so', 'libpython.zip.so']:
        with ZipFile(BytesIO(apk.read('lib/arm64-v8a/' + package))) as runtime:
            assert runtime.testzip() is None, package
    assert any(sha256(apk.read(item)).hexdigest() == expected for item in apk.infolist()
               if item.filename.startswith('res/') and item.file_size > 2_000_000), 'missing pinned yt-dlp'
print('Verified yt-dlp 2026.12.12, Python, Node.js, QuickJS, FFmpeg, FFprobe and Rust ARM64 payloads')
