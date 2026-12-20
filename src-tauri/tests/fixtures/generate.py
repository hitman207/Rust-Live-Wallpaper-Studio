"""Generate the tiny deterministic binary fixtures used by the Task 4 tests.

Run with: python src-tauri/tests/fixtures/generate.py
Requires Pillow (already installed on this machine).
"""
from pathlib import Path

from PIL import Image

HERE = Path(__file__).resolve().parent

# 32x20 PNG with a simple gradient so accent colour is deterministic.
png = Image.new("RGB", (32, 20))
for x in range(32):
    for y in range(20):
        png.putpixel((x, y), ((x * 8) % 256, (y * 12) % 256, 120))
png.save(HERE / "sample.png", format="PNG")

# 16x16 animated GIF: two frames, 200 ms + 100 ms = 300 ms total.
frames = [Image.new("RGB", (16, 16), c) for c in ((20, 180, 90), (200, 40, 70))]
frames[0].save(
    HERE / "sample.gif",
    save_all=True,
    append_images=frames[1:],
    duration=[200, 100],
    loop=0,
)

# Minimal ISO BMFF `ftyp` box (major brand `isom`).
ftyp = (
    (20).to_bytes(4, "big")
    + b"ftyp"
    + b"isom"
    + (512).to_bytes(4, "big")
    + b"isomiso2avc1mp41"
)
(HERE / "sample_mp4_header.bin").write_bytes(ftyp)

print("wrote", sorted(p.name for p in HERE.iterdir() if p.suffix != ".py"))
