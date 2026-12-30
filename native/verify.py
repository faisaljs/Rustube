"""Audit a packaged Rustube release or the unsigned F-Droid build."""
from hashlib import sha256
import os
from pathlib import Path
import subprocess
import sys
from xml.etree import ElementTree
from zipfile import ZipFile

root = Path(__file__).resolve().parent
manifest = ElementTree.parse(root / "AndroidManifest.xml").getroot()
android = "{http://schemas.android.com/apk/res/android}"
tools = Path(os.environ["ANDROID_HOME"]) / "build-tools" / os.getenv("RUSTUBE_BUILD_TOOLS", "37.0.0")
abis = ["arm64-v8a", "armeabi-v7a", "x86", "x86_64"]
cert = (root / "release-cert.sha256").read_text().strip()
source = b"api.github.com/repos/faisaljs/Rustube/releases/latest"

# The window process exits after NativeActivity teardown. A task dismissal
# must never take the foreground queue down with it.
service = manifest.find(f"application/service[@{android}name='io.github.faisaljs.rustube.DownloadService']")
if (service is None or service.get(android + "process") != ":downloads"
        or service.get(android + "stopWithTask") != "false"):
    raise SystemExit("DownloadService must outlive the UI process")


def require(condition, problem):
    if not condition:
        raise SystemExit(f"{apk.name}: {problem}")


for mode in sys.argv[1:] or ["release", "fdroid"]:
    if mode not in ("release", "fdroid"):
        raise SystemExit("Choose release or fdroid")
    folder = root / "target" / mode
    signed = mode == "release"
    with ZipFile(folder / "Rustube-universal.apk") as full:
        for target in (abis if signed else []) + ["universal"]:
            apk = folder / f"Rustube-{target}.apk"
            digest = apk.with_suffix(".apk.sha256").read_text().split()[0]
            require(sha256(apk.read_bytes()).hexdigest() == digest, "checksum mismatch")
            info = subprocess.check_output([tools / "aapt2", "dump", "badging", apk], text=True)
            require(f"name='{manifest.get('package')}'" in info, "incorrect package")
            require("launchable-activity: name='io.github.faisaljs.rustube.RustubeActivity'" in info,
                    "missing share activity")
            require("application-debuggable" not in info, "debuggable build")
            require(("android.permission.REQUEST_INSTALL_PACKAGES" in info) == signed, "wrong installer permission")
            for field in ("versionCode", "versionName"):
                require(f"{field}='{manifest.get(android + field)}'" in info, field)
            subprocess.run([tools / "zipalign", "-c", "-P", "16", "4", apk], check=True)
            result = subprocess.run([tools / "apksigner", "verify", "--print-certs", apk],
                                    capture_output=True, text=True)
            if signed:
                require(result.returncode == 0 and f"certificate SHA-256 digest: {cert}" in result.stdout,
                        "release signature mismatch")
            else:
                require(result.returncode != 0 and "APK Sig Block 42".encode() not in apk.read_bytes(),
                        "expected unsigned APK")
            with ZipFile(apk) as z:
                expected = {f"lib/{abi}/{lib}.so" for abi in (abis if target == "universal" else [target])
                            for lib in ["librustube", "libffmpeg"]}
                require({n for n in z.namelist() if n.startswith("lib/")} == expected, "ABI or library mismatch")
                require([n for n in z.namelist() if n.endswith(".dex")] == ["classes.dex"], "incorrect bridge")
                dex = z.read("classes.dex")
                require(dex == full.read("classes.dex") and dex.startswith(b"dex\n"), "bridge mismatch")
                for cls in [b"RustubeActivity", b"DownloadService"]:
                    require(b"Lio/github/faisaljs/rustube/" + cls + b";" in dex, "missing Android class")
                require(b"stopUi" in dex, "missing UI teardown bridge")
                for permission in ["FOREGROUND_SERVICE", "FOREGROUND_SERVICE_DATA_SYNC", "POST_NOTIFICATIONS", "WAKE_LOCK"]:
                    require(f"name='android.permission.{permission}'" in info, f"missing {permission}")
                for name in expected:
                    data = z.read(name)
                    require(data.startswith(b"\x7fELF") and data == full.read(name), name)
                    if name.endswith("librustube.so"):
                        require((source in data) == signed, "wrong update channel")
                        for callback in [b"RustubeActivity_receive", b"RustubeActivity_stopUi",
                                         b"DownloadService_drain", b"DownloadService_command"]:
                            require(b"Java_io_github_faisaljs_rustube_" + callback in data, "missing JNI callback")
            print(mode, apk.name, "OK")
