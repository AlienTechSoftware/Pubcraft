#!/usr/bin/env python3
"""Draw the program's icon: assets/app-icon/pubcraft-<size>.png and pubcraft.ico.

The pictures are kept in the repository; run this only to change them. Needs Pillow.
"""

from pathlib import Path

from PIL import Image, ImageDraw

OUT = Path(__file__).resolve().parent.parent / "assets" / "app-icon"
TEAL, PAPER, PAPER_SHADE, INK = "#008585", "#f2ecdd", "#e5deca", "#111110"
SKY, SUN = "#a8ddd0", "#f6bf57"
SCALE = 4


def draw(size: int) -> Image.Image:
    """Draw a print spread on a teal tile, using a 96-unit grid."""
    side = size * SCALE
    im = Image.new("RGBA", (side, side), (0, 0, 0, 0))
    unit = side / 96

    def bounds(x0, y0, x1, y1):
        return tuple(value * unit for value in (x0, y0, x1, y1))

    ImageDraw.Draw(im).rounded_rectangle(bounds(1, 1, 95, 95), radius=22 * unit, fill=TEAL)

    # Tilt the paper as a unit so the tile keeps its upright silhouette.
    spread = Image.new("RGBA", (side, side))
    draw_spread = ImageDraw.Draw(spread)
    stroke = 3.2 if size >= 32 else 4.2

    def points(vertices):
        return [(x * unit, y * unit) for x, y in vertices]

    def rule(x0, x1, y, thickness):
        draw_spread.rounded_rectangle(
            bounds(x0, y - thickness / 2, x1, y + thickness / 2),
            radius=thickness * unit / 2,
            fill=INK,
        )

    outline = [(12, 21), (31, 21), (48, 25), (65, 21), (84, 21),
               (84, 68), (65, 68), (48, 72), (31, 68), (12, 68)]
    draw_spread.polygon(points([(x, y + 4) for x, y in outline]), fill=INK)
    draw_spread.polygon(points(outline), fill=PAPER)
    draw_spread.polygon(points(outline[2:8]), fill=PAPER_SHADE)
    draw_spread.line(points([*outline, outline[0]]), fill=INK, width=round(stroke * unit), joint="curve")
    draw_spread.line(points([(48, 25), (48, 72)]), fill=INK, width=round(stroke * unit))

    # A picture and caption on the left, with a headline and body copy on the right.
    draw_spread.rounded_rectangle(bounds(18, 30, 42, 54), radius=2 * unit, fill=INK)
    draw_spread.rectangle(bounds(20, 32, 40, 52), fill=SKY)
    draw_spread.ellipse(bounds(22, 34, 28, 40), fill=SUN)
    draw_spread.polygon(points([(20, 52), (26, 44), (30, 47), (36, 39), (40, 44), (40, 52)]), fill=TEAL)
    rule(19, 38, 60, stroke)
    rule(54, 77, 32, 5)
    rows = [(43, 77), (50, 77), (57, 70)] if size >= 32 else [(44, 77), (56, 71)]
    for y, right in rows:
        rule(54, right, y, stroke)

    im.alpha_composite(spread.rotate(8, resample=Image.Resampling.BICUBIC))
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
