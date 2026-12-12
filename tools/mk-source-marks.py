#!/usr/bin/env python3
"""Plyńuvio: build the Nuvio source mark a poster wears (`plx_ui::widgets::source_mark`).

The mark is Nuvio's own app icon, `pkg/largeIcon.png`, the picture this package already ships as
its launcher tile: nothing is redrawn. Its flat background is cut away (a flood fill from the
border, so the dark inner triangle of the logo stays), the logo is cropped square and scaled to
`SIZE` px, and the result is written as raw straight-alpha RGBA, which `widgets` uploads once with
`plx_gfx::gfx::upload_rgba`. Transparent pixels take the colour of the ink next to them so linear
filtering never pulls a dark fringe into the edge.

Run from the repository root after the icon changes:  python3 tools/mk-source-marks.py
"""
import pathlib
import sys

from PIL import Image

ROOT = pathlib.Path(__file__).resolve().parent.parent
SRC = ROOT / "pkg/largeIcon.png"
OUT = ROOT / "assets/marks/nuvio-mark-48.rgba"
SIZE = 48
TOLERANCE = 24


def main() -> int:
    im = Image.open(SRC).convert("RGB")
    w, h = im.size
    px = im.load()
    bg = px[0, 0]
    near = lambda c: sum(abs(a - b) for a, b in zip(c, bg)) <= TOLERANCE
    outside = [[False] * w for _ in range(h)]
    stack = [(x, y) for x in range(w) for y in (0, h - 1)] + [(x, y) for y in range(h) for x in (0, w - 1)]
    while stack:
        x, y = stack.pop()
        if outside[y][x] or not near(px[x, y]):
            continue
        outside[y][x] = True
        for nx, ny in ((x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)):
            if 0 <= nx < w and 0 <= ny < h and not outside[ny][nx]:
                stack.append((nx, ny))
    rgba = Image.new("RGBA", (w, h))
    out = rgba.load()
    for y in range(h):
        for x in range(w):
            r, g, b = px[x, y]
            out[x, y] = (r, g, b, 0 if outside[y][x] else 255)
    box = rgba.getbbox()
    rgba = rgba.crop(box)
    side = max(rgba.size)
    square = Image.new("RGBA", (side, side), (0, 0, 0, 0))
    square.paste(rgba, ((side - rgba.width) // 2, (side - rgba.height) // 2))
    # Scale premultiplied, then divide back out, so the edge keeps the ink's own colour.
    pre = Image.new("RGBA", square.size)
    sp, pp = square.load(), pre.load()
    for y in range(side):
        for x in range(side):
            r, g, b, a = sp[x, y]
            pp[x, y] = (r * a // 255, g * a // 255, b * a // 255, a)
    small = pre.resize((SIZE, SIZE), Image.LANCZOS)
    s = small.load()
    rgb = [[None] * SIZE for _ in range(SIZE)]
    alpha = [[0] * SIZE for _ in range(SIZE)]
    for y in range(SIZE):
        for x in range(SIZE):
            r, g, b, a = s[x, y]
            alpha[y][x] = a
            if a:
                rgb[y][x] = (min(255, r * 255 // a), min(255, g * 255 // a), min(255, b * 255 // a))
    # Bleed: each transparent pixel takes the mean of its coloured neighbours, ring by ring.
    while any(c is None for row in rgb for c in row):
        grown = [row[:] for row in rgb]
        for y in range(SIZE):
            for x in range(SIZE):
                if rgb[y][x] is not None:
                    continue
                around = [rgb[ny][nx] for nx, ny in ((x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1))
                          if 0 <= nx < SIZE and 0 <= ny < SIZE and rgb[ny][nx] is not None]
                if around:
                    grown[y][x] = tuple(sum(c[i] for c in around) // len(around) for i in range(3))
        rgb = grown
    data = bytearray()
    for y in range(SIZE):
        for x in range(SIZE):
            data += bytes((*rgb[y][x], alpha[y][x]))
    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_bytes(bytes(data))
    print(f"{OUT.relative_to(ROOT)}: {SIZE}x{SIZE} RGBA, {len(data)} bytes")
    return 0


if __name__ == "__main__":
    sys.exit(main())
