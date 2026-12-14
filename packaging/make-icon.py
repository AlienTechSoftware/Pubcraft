#!/usr/bin/env python3
"""Draw the program's icon: assets/app-icon/pubcraft-<size>.png and pubcraft.ico.

The pictures are kept in the repository; run this only to change them. Needs Pillow.
"""

from pathlib import Path

from PIL import Image, ImageDraw

OUT = Path(__file__).resolve().parent.parent / "assets" / "app-icon"
TEAL, DEEP, PAPER, INK, SUN, SKY, HILL = "#0c8a7a", "#075e54", "#ffffff", "#b9c9c6", "#f2b134", "#cfe9e5", "#0c8a7a"
SCALE = 4


def draw(size: int) -> Image.Image:
    """A laid-out page (headline, picture, two columns of text) on a teal tile, in 64ths of the side."""
    side = size * SCALE
    im = Image.new("RGBA", (side, side), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    u = side / 64

    def box(x0, y0, x1, y1, fill, r=0.0):
        d.rounded_rectangle([x0 * u, y0 * u, x1 * u - 1, y1 * u - 1], radius=r * u, fill=fill)

    box(2, 2, 62, 62, TEAL, 13)
    box(17, 11, 51, 56, DEEP, 2)
    box(14, 8, 48, 53, PAPER, 2)
    box(18, 12.5, 44, 17.5, TEAL, 0.8)
    box(18, 21, 44, 35, SKY)
    d.ellipse([21 * u, 23 * u, 26 * u, 28 * u], fill=SUN)
    d.polygon([(22 * u, 35 * u), (33 * u, 24.5 * u), (44 * u, 35 * u)], fill=HILL)
    # Fine lines only smear at the smallest sizes: fewer and thicker there.
    rows = [(38.5, 41), (43, 45.5), (47.5, 50)] if size >= 48 else [(38.5, 42.5), (45.5, 49.5)]
    for top, bottom in rows:
        box(18, top, 29.8, bottom, INK)
        box(32.2, top, 44, bottom, INK)
    return im.resize((size, size), Image.LANCZOS)


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    for size in (32, 64, 128, 256, 512):
        draw(size).save(OUT / f"pubcraft-{size}.png", optimize=True)
    sizes = [16, 24, 32, 48, 64, 128, 256]
    images = [draw(s) for s in sizes]
    images[-1].save(OUT / "pubcraft.ico", sizes=[(s, s) for s in sizes], append_images=images[:-1])


if __name__ == "__main__":
    main()
