"""Render Sagra.tv PNG icon assets from the same geometry as the SVG logo."""

import math
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter

ROOT = Path(__file__).resolve().parent
SIZE = 512


def bezier(p0, p1, p2, p3, steps):
    points = []
    for i in range(steps + 1):
        t = i / steps
        mt = 1 - t
        x = mt**3 * p0[0] + 3 * mt**2 * t * p1[0] + 3 * mt * t**2 * p2[0] + t**3 * p3[0]
        y = mt**3 * p0[1] + 3 * mt**2 * t * p1[1] + 3 * mt * t**2 * p2[1] + t**3 * p3[1]
        points.append((x, y))
    return points


def s_curve():
    segments = [
        ((340, 150), (310, 112), (236, 104), (186, 130)),
        ((186, 130), (134, 158), (124, 212), (166, 244)),
        ((166, 244), (206, 272), (284, 278), (324, 304)),
        ((324, 304), (368, 334), (358, 394), (300, 410)),
        ((300, 410), (250, 422), (190, 408), (158, 378)),
    ]
    points = []
    for segment in segments:
        part = bezier(*segment, 60)
        points.extend(part if not points else part[1:])
    return points


def lerp_color(t):
    start = (124, 92, 255)
    end = (0, 212, 255)
    return tuple(int(start[i] + (end[i] - start[i]) * t) for i in range(3))


def draw_logo(image, scale=1.0):
    draw = ImageDraw.Draw(image)
    points = [(x * scale, y * scale) for x, y in s_curve()]
    width = int(54 * scale)
    radius = width / 2
    total = len(points)
    for index, (x, y) in enumerate(points):
        color = lerp_color(index / max(total - 1, 1))
        r = radius
        draw.ellipse((x - r, y - r, x + r, y + r), fill=color)
    # Play badge
    cx, cy, r = 384 * scale, 356 * scale, 64 * scale
    draw.ellipse((cx - r, cy - r, cx + r, cy + r), fill=(8, 9, 13), outline=(124, 92, 255), width=max(1, int(10 * scale)))
    triangle = [(366 * scale, 324 * scale), (366 * scale, 388 * scale), (418 * scale, 356 * scale)]
    draw.polygon(triangle, fill=(0, 212, 255))


def render_store_icon():
    image = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    # Radial-ish dark background built from a base color plus a soft glow.
    base = Image.new("RGB", (SIZE, SIZE), (8, 9, 13))
    glow = Image.new("RGB", (SIZE, SIZE), (8, 9, 13))
    glow_draw = ImageDraw.Draw(glow)
    glow_draw.ellipse((-120, -160, 420, 380), fill=(28, 22, 64))
    glow = glow.filter(ImageFilter.GaussianBlur(90))
    background = Image.blend(base, glow, 0.9)
    image.paste(background, (0, 0))
    draw_logo(image, 1.0)
    image.save(ROOT / "icon-512.png")

    # Adaptive icon foreground: transparent with safe-zone padding.
    fg = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    draw_logo(fg, 0.66)
    fg.save(ROOT / "icon-foreground-512.png")

    # Monochrome notification / themed icon.
    mono = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    mono_draw = ImageDraw.Draw(mono)
    points = s_curve()
    radius = 27
    for x, y in points:
        mono_draw.ellipse((x - radius, y - radius, x + radius, y + radius), fill=(255, 255, 255, 255))
    cx, cy, r = 384, 356, 64
    mono_draw.ellipse((cx - r, cy - r, cx + r, cy + r), fill=(0, 0, 0, 0), outline=(255, 255, 255, 255), width=10)
    mono_draw.polygon([(366, 324), (366, 388), (418, 356)], fill=(255, 255, 255, 255))
    mono.save(ROOT / "icon-mono-512.png")

    # Preview with rounded corners for the README.
    rounded = image.copy()
    mask = Image.new("L", (SIZE, SIZE), 0)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, SIZE - 1, SIZE - 1), radius=112, fill=255)
    rounded.putalpha(mask)
    rounded.save(ROOT / "icon-rounded-512.png")


if __name__ == "__main__":
    render_store_icon()
    print("Rendered branding icons in", ROOT)
