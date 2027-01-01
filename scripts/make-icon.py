#!/usr/bin/env python3
"""Build mac/icon.icns and mac/icon-small.png from mac/icon.png (1024 x 1024). Needs Pillow."""
from pathlib import Path

from PIL import Image

mac = Path(__file__).resolve().parents[1] / "mac"
icon = Image.open(mac / "icon.png").convert("RGBA")
icon.save(mac / "icon.icns")
# Shown inside the app and in the README.
icon.resize((256, 256), Image.Resampling.LANCZOS).save(mac / "icon-small.png", optimize=True)
