#!/usr/bin/env python3
"""Check that a version is ready to release and print its notes: scripts/release-notes.py 2.10.0

The version must be the same in Cargo.toml, Cargo.lock and mac/Info.plist, and CHANGELOG.md
must have a dated section for it, `## [2.10.0] - YYYY-MM-DD`.
"""
import plistlib
import re
import sys
import tomllib
from pathlib import Path

root = Path(__file__).resolve().parents[1]
version = sys.argv[1].removeprefix("v") if len(sys.argv) > 1 and sys.argv[1] else tomllib.loads((root / "Cargo.toml").read_text())["package"]["version"]
plist = plistlib.loads((root / "mac/Info.plist").read_bytes())
found = {
    "Cargo.toml": tomllib.loads((root / "Cargo.toml").read_text())["package"]["version"],
    "Cargo.lock": next(p["version"] for p in tomllib.loads((root / "Cargo.lock").read_text())["package"] if p["name"] == "maildown"),
    "mac/Info.plist": plist["CFBundleShortVersionString"],
    "mac/Info.plist (CFBundleVersion)": plist["CFBundleVersion"],
}
wrong = [f"{name} says {value}" for name, value in found.items() if value != version]
if wrong:
    sys.exit(f"Not ready to release {version}: {'; '.join(wrong)}")
section = re.search(rf"^## \[{re.escape(version)}\] - \d{{4}}-\d\d-\d\d\n(.*?)(?=^## |\Z)", (root / "CHANGELOG.md").read_text(), re.M | re.S)
if not section or not section[1].strip():
    sys.exit(f"Not ready to release {version}: CHANGELOG.md has no dated section for it")
print("For Macs with Apple silicon and macOS 14 or later, and for 64-bit Windows 10 and 11. Download one of the ZIP files below; the source code files are not the app.\n")
print(f"- **Maildown-{version}.zip**: the regular app for the Mac. Choose this one if you are not sure.")
print(f"- **Maildown-Chromium-{version}.zip**: a trial version that shows mail pages with Chromium instead of the engine of macOS. It has its own sign-ins, takes about 300 MB and does not look for updates.")
print(f"- **Maildown-Windows-{version}.zip**: a trial version for Windows.\n\nBoth Mac apps install as Maildown, so putting one in Applications replaces the other. About Maildown shows which one you have.\n")
print("The apps are not notarized by Apple or signed for Windows, so see the README for how to open them the first time.\n")
print(section[1].strip())
