#!/usr/bin/env python3
"""Build mac/icon.icns, mac/icon-small.png and windows/icon.ico from mac/icon.png (1024 x 1024). Needs Pillow.

mac/icon-32.png is the drawing for small sizes, used at 32 pixels and below on the Mac and 24 on Windows, where the full one blurs.
"""
from pathlib import Path

from PIL import Image

mac = Path(__file__).resolve().parents[1] / "mac"
icon = Image.open(mac / "icon.png").convert("RGBA")
tiny = Image.open(mac / "icon-32.png").convert("RGBA")
icon.save(mac / "icon.icns", append_images=[tiny])
# Shown inside the app and in the README.
icon.resize((256, 256), Image.Resampling.LANCZOS).save(mac / "icon-small.png", optimize=True)


def filled(image):
    """Without the empty margin. Mac icons need it; on Windows it makes the icon look small beside others."""
    return image.crop(image.getchannel("A").point(lambda a: 255 * (a > 128)).getbbox())


sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
# The small drawing is only 26 pixels wide without its margin, so above 24 it would have to be enlarged.
images = [filled(tiny if n <= 24 else icon).resize((n, n), Image.Resampling.LANCZOS) for n in sizes]
images[-1].save(mac.parent / "windows/icon.ico", sizes=[(n, n) for n in sizes], append_images=images[:-1])
