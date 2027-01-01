#!/usr/bin/env python3
"""Build mac/icon.icns from mac/icon.svg. Needs rsvg-convert (librsvg) and Pillow."""
import io
import subprocess
from pathlib import Path

from PIL import Image

mac = Path(__file__).resolve().parents[1] / "mac"
png = subprocess.run(["rsvg-convert", "-w", "1024", str(mac / "icon.svg")], capture_output=True, check=True).stdout
Image.open(io.BytesIO(png)).convert("RGBA").save(mac / "icon.icns")
