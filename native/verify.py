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
                require(not any(n.endswith(".dex") for n in z.namelist()), "unexpected bytecode")
                for name in expected:
                    data = z.read(name)
                    require(data.startswith(b"\x7fELF") and data == full.read(name), name)
                    if name.endswith("librustube.so"):
                        require((source in data) == signed, "wrong update channel")
            print(mode, apk.name, "OK")
