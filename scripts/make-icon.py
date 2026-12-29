# PixelR, https://github.com/Rover1218/PixelR
# Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
# Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

# Draws the app icon, a sibling of PixelPerch's: the same blue-violet glass
# tile, with a pulse line that ends in PixelPerch's cyan light; and the one of
# the explorer's window, with a folder in its place. Every size is drawn on its
# own, so the small ones stay crisp.
#
#   python scripts/make-icon.py
import os

from PIL import Image, ImageDraw

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SIZES = [16, 20, 24, 32, 40, 48, 64, 96, 128, 256]
SS = 8  # supersampling

TOP = (98, 132, 255)
BOTTOM = (124, 66, 246)
LINE = (255, 255, 255)
LIGHT = (54, 227, 240)
# The pulse, in parts of the tile.
PULSE = [(0.16, 0.56), (0.33, 0.56), (0.44, 0.27), (0.57, 0.76), (0.67, 0.50), (0.80, 0.50)]


def lerp(a, b, t):
    return tuple(round(x + (y - x) * t) for x, y in zip(a, b))


def draw_folder(d, tile, w):
    at = lambda x, y: (tile[0] + x * w, tile[1] + y * w)
    r = w * 0.05
    # The back with its tab, then the front, a little lower.
    d.rounded_rectangle(at(0.20, 0.27) + at(0.50, 0.50), r, fill=LINE + (200,))
    d.rounded_rectangle(at(0.20, 0.34) + at(0.80, 0.72), r, fill=LINE + (200,))
    d.rounded_rectangle(at(0.20, 0.42) + at(0.80, 0.74), r, fill=LINE + (255,))
    d.rounded_rectangle(at(0.28, 0.62) + at(0.48, 0.67), w * 0.025, fill=LIGHT + (255,))


def draw(size, folder=False):
    n = size * SS
    pad = max(1, round(size * 0.06)) * SS if size >= 24 else SS // 2
    tile = (pad, pad, n - pad, n - pad)
    w = tile[2] - tile[0]

    grad = Image.new("RGBA", (n, n))
    px = grad.load()
    for y in range(n):
        for x in range(n):
            px[x, y] = lerp(TOP, BOTTOM, (x + y) / (2 * n)) + (255,)
    mask = Image.new("L", (n, n), 0)
    ImageDraw.Draw(mask).rounded_rectangle(tile, round(w * 0.24), fill=255)
    img = Image.new("RGBA", (n, n), (0, 0, 0, 0))
    img.paste(grad, (0, 0), mask)

    # Glass sheen over the top half.
    sheen = Image.new("RGBA", (n, n), (0, 0, 0, 0))
    sd = ImageDraw.Draw(sheen)
    half = tile[1] + w // 2
    for y in range(tile[1], half):
        a = round(46 * (1 - (y - tile[1]) / (half - tile[1])))
        sd.line([(tile[0], y), (tile[2], y)], fill=(255, 255, 255, a))
    clipped = Image.new("RGBA", (n, n), (0, 0, 0, 0))
    clipped.paste(sheen, (0, 0), mask)
    img = Image.alpha_composite(img, clipped)

    d = ImageDraw.Draw(img)
    if folder:
        # Drawn on its own layer: half transparent parts have to mix.
        layer = Image.new("RGBA", (n, n), (0, 0, 0, 0))
        draw_folder(ImageDraw.Draw(layer), tile, w)
        return Image.alpha_composite(img, layer).resize((size, size), Image.LANCZOS)
    pts = [(tile[0] + x * w, tile[1] + y * w) for x, y in PULSE]
    thick = max(round(w * 0.085), round(1.6 * SS))
    d.line(pts, fill=LINE + (255,), width=thick, joint="curve")
    for x, y in pts[:-1]:
        d.ellipse((x - thick / 2, y - thick / 2, x + thick / 2, y + thick / 2), fill=LINE + (255,))
    x, y = pts[-1]
    r = max(w * 0.085, 1.5 * SS)
    d.ellipse((x - r, y - r, x + r, y + r), fill=LIGHT + (255,))
    return img.resize((size, size), Image.LANCZOS)


if __name__ == "__main__":
    for name, folder in [("pixelr.ico", False), ("files.ico", True)]:
        frames = [draw(s, folder) for s in SIZES]
        frames[-1].save(os.path.join(ROOT, "res", name), sizes=[(s, s) for s in SIZES], append_images=frames[:-1])
    print("icon written:", SIZES)
