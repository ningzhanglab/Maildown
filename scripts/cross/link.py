#!/usr/bin/env python3
"""Linker wrapper for cross-build.sh: passes rustc's arguments to ld64.lld with our stubs."""
import json
import os
import subprocess
import sys
from pathlib import Path

here = Path(__file__).resolve().parent
stubs = here.parents[1] / "target" / "stubs"
SKIP = {"-arch": 2, "-target": 2, "-isysroot": 2, "-platform_version": 4, "-nodefaultlibs": 1}

args, rest = [], sys.argv[1:]
while rest:
    if rest[0] in SKIP:
        rest = rest[SKIP[rest[0]]:]
        continue
    arg = rest.pop(0)
    args += arg[4:].split(",") if arg.startswith("-Wl,") else [arg]

lookup = json.loads((here / "symbols.json").read_text())["dynamic_lookup"]
command = [os.environ.get("LD64", "ld64.lld"), "--error-limit=0", "-arch", "arm64",
           "-platform_version", "macos", "14.0", "14.0", "-syslibroot", str(stubs),
           f"-F{stubs}/frameworks", f"-L{stubs}/lib", "-lSystem"]
for symbol in lookup:
    command += ["-U", symbol]
sys.exit(subprocess.run(command + args).returncode)
