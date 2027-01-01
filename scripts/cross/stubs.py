#!/usr/bin/env python3
"""Write linker stubs (.tbd) for the macOS libraries Maildown links to.

The stubs only name public system symbols; they contain no Apple code. symbols.json
lists what the program uses. Symbols under "dynamic_lookup" are found by macOS at
launch. If a dependency update makes the linker report an undefined symbol, add it
there under the library that provides it.
"""
import json
from pathlib import Path

here = Path(__file__).resolve().parent
out = here.parents[1] / "target" / "stubs"
symbols = json.loads((here / "symbols.json").read_text())
FRAMEWORKS = {"AppKit": "C", "ApplicationServices": "A", "Carbon": "A", "CoreFoundation": "A",
              "CoreGraphics": "A", "CoreVideo": "A", "Foundation": "C", "WebKit": "A"}
LIBRARIES = {"System": ("libSystem.B", "System"), "c": ("libSystem.B", "System"), "m": ("libSystem.B", "System"),
             "iconv": ("libiconv.2", "iconv"), "objc": ("libobjc.A", "objc")}


def write(path, install_name, names=()):
    path.parent.mkdir(parents=True, exist_ok=True)
    text = ("--- !tapi-tbd\ntbd-version: 4\ntargets: [ arm64-macos ]\n"
            f"install-name: '{install_name}'\ncurrent-version: 1\ncompatibility-version: 1\n")
    if names:
        text += "exports:\n  - targets: [ arm64-macos ]\n    symbols: [ " + ", ".join(f"'{n}'" for n in names) + " ]\n"
    path.write_text(text + "...\n")


for name, version in FRAMEWORKS.items():
    write(out / "frameworks" / f"{name}.framework" / f"{name}.tbd",
          f"/System/Library/Frameworks/{name}.framework/Versions/{version}/{name}")
for name, (dylib, key) in LIBRARIES.items():
    write(out / "lib" / f"lib{name}.tbd", f"/usr/lib/{dylib}.dylib", symbols.get(key, ()))
