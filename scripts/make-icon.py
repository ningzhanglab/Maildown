#!/usr/bin/env python3
"""Draw the app icon: a letter dropping into a mail slot. Needs Pillow.

Writes mac/icon.icns. Pass a file name to also save a PNG preview.
"""
import sys
from pathlib import Path

from PIL import Image, ImageDraw

SIZE = 2048  # drawn at twice the final size, then scaled down for smooth edges
TILE, SLOT, PAPER, FOLD = "#33485a", "#182631", "#f6f5f1", "#b4bfc7"

image = Image.new("RGBA", (SIZE, SIZE))
draw = ImageDraw.Draw(image)
draw.rounded_rectangle((200, 200, 1848, 1848), 370, fill=TILE)
draw.rounded_rectangle((400, 1360, 1648, 1500), 70, fill=SLOT)

# The letter is cut off halfway down the slot, so it looks partly inside.
letter = Image.new("RGBA", (SIZE, SIZE))
pen = ImageDraw.Draw(letter)
pen.rounded_rectangle((530, 540, 1518, 1600), 64, fill=PAPER)
pen.line((540, 600, 1024, 1030, 1508, 600), fill=FOLD, width=60, joint="curve")
sheet = Image.new("L", (SIZE, SIZE))
ImageDraw.Draw(sheet).rounded_rectangle((530, 540, 1518, 1600), 64, fill=255)
sheet.paste(0, (0, 1430, SIZE, SIZE))
image.paste(letter, (0, 0), sheet)

image = image.resize((1024, 1024), Image.LANCZOS)
image.save(Path(__file__).resolve().parents[1] / "mac" / "icon.icns")
if len(sys.argv) > 1:
    image.save(sys.argv[1])
