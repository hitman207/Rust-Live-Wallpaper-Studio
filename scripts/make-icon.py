"""Render the chosen logo SVG into every icon size Tauri expects.

Usage: python scripts/make-icon.py [path/to/logo.svg]
"""

import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_SVG = ROOT / "assets" / "logo-options" / "logo-1-minimal-round-opaque.svg"
ICONS = ROOT / "src-tauri" / "icons"


def edge_path() -> Path:
    candidates = [
        Path(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"),
        Path(r"C:\Program Files\Microsoft\Edge\Application\msedge.exe"),
    ]
    for candidate in candidates:
        if candidate.exists():
            return candidate
    raise SystemExit("Microsoft Edge was not found; it is needed to rasterize the SVG")


def render(svg: Path, target: Path) -> Image.Image:
    subprocess.run(
        [
            str(edge_path()),
            "--headless",
            "--disable-gpu",
            "--hide-scrollbars",
            "--default-background-color=00000000",
            f"--screenshot={target}",
            "--window-size=512,512",
            svg.resolve().as_uri(),
        ],
        check=True,
        capture_output=True,
    )
    image = Image.open(target).convert("RGBA")
    if image.size != (512, 512):
        image = image.resize((512, 512), Image.Resampling.LANCZOS)
    return image


def main() -> None:
    svg = Path(sys.argv[1]) if len(sys.argv) > 1 else DEFAULT_SVG
    if not svg.is_file():
        raise SystemExit(f"logo not found: {svg}")
    ICONS.mkdir(parents=True, exist_ok=True)

    with tempfile.TemporaryDirectory() as directory:
        image = render(svg, Path(directory) / "source.png")
        image.save(ICONS / "icon.png")

        sizes = {
            "32x32.png": 32,
            "128x128.png": 128,
            "128x128@2x.png": 256,
            "Square30x30Logo.png": 30,
            "Square44x44Logo.png": 44,
            "Square71x71Logo.png": 71,
            "Square89x89Logo.png": 89,
            "Square107x107Logo.png": 107,
            "Square142x142Logo.png": 142,
            "Square150x150Logo.png": 150,
            "Square284x284Logo.png": 284,
            "Square310x310Logo.png": 310,
            "StoreLogo.png": 50,
        }
        for name, size in sizes.items():
            image.resize((size, size), Image.Resampling.LANCZOS).save(ICONS / name)

        image.save(
            ICONS / "icon.ico",
            sizes=[(16, 16), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)],
        )

    print(f"icons written from {svg.name} to {ICONS}")


if __name__ == "__main__":
    main()
