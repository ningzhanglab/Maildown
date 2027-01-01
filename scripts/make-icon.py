#!/usr/bin/env python3
"""Build mac/icon.icns, mac/icon-small.png and windows/icon.ico from mac/icon.png (1024 x 1024). Needs Pillow.

mac/icon-32.png is a simpler drawing, used at 32 pixels and below, where the full one blurs.
"""
from pathlib import Path

from PIL import Image

mac = Path(__file__).resolve().parents[1] / "mac"
icon = Image.open(mac / "icon.png").convert("RGBA")
tiny = Image.open(mac / "icon-32.png").convert("RGBA")
icon.save(mac / "icon.icns", append_images=[tiny])
# Shown inside the app and in the README.
icon.resize((256, 256), Image.Resampling.LANCZOS).save(mac / "icon-small.png", optimize=True)
sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
images = [(tiny if n <= 32 else icon).resize((n, n), Image.Resampling.LANCZOS) for n in sizes]
images[-1].save(mac.parent / "windows/icon.ico", sizes=[(n, n) for n in sizes], append_images=images[:-1])
