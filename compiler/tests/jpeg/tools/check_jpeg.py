"""Checks the pixel lines of `expected.txt` (the first lines, `name WxH crc`) against Pillow's decoder (libjpeg-turbo).

    python check_jpeg.py            # from anywhere

Prints the files whose size or CRC-32 of the RGBA pixels differs, and exits with 1 if there are any.
"""
import sys
import zlib
from pathlib import Path

import PIL
from PIL import Image

root = Path(__file__).resolve().parent.parent
bad = 0
seen = 0
for line in (root / "expected.txt").read_text().splitlines():
    parts = line.split(" ")
    if len(parts) != 3 or "x" not in parts[1] or not (root / "data" / (parts[0] + ".jpg")).exists():
        continue
    im = Image.open(root / "data" / (parts[0] + ".jpg"))
    im.load()
    rgba = im.convert("RGBA")
    got = f"{parts[0]} {rgba.width}x{rgba.height} {zlib.crc32(rgba.tobytes()):08x}"
    seen += 1
    if got != line:
        bad += 1
        print("DIFFERS", line, "Pillow:", got)
print(f"{seen} files, {bad} differ (Pillow {PIL.__version__})")
sys.exit(1 if bad else 0)
