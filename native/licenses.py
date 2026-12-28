"""Collect notices shipped with the locked Android crates for inclusion in the APK."""
import json
from pathlib import Path
import subprocess
import sys

metadata = subprocess.check_output([
    "cargo", "metadata", "--locked", "--format-version", "1",
    "--filter-platform", "aarch64-linux-android", *sys.argv[1:]
])
notices = {}
for package in json.loads(metadata)["packages"]:
    if package["source"] is None:
        continue
    name = package["name"]
    print(name, package["version"], package["license"], package["repository"] or "")
    root = Path(package["manifest_path"]).parent
    files = [p for p in root.iterdir() if p.name.lower().startswith(("license", "licence", "copying", "notice"))]
    if name == "epaint_default_fonts":
        files.extend((root / "fonts").glob("*.txt"))
    for path in sorted(files):
        if path.is_file():
            content = path.read_text(encoding="utf-8", errors="replace").strip()
            notices.setdefault(content, []).append(name + "/" + path.name)
for license_text, labels in notices.items():
    print("\n", ", ".join(labels), "\n", license_text)
