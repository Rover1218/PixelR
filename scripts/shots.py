# PixelR, https://github.com/Rover1218/PixelR
# Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
# Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

"""Draws the app's pictures with its own code and made-up content, as PNG.

    python scripts/shots.py [folder]     (needs Pillow; the default is .tmp/shots)

Tests called `picture_...` write raw pixels into the folder named in
PIXELR_SHOTS; this runs them and turns those into pictures.
"""
import glob
import os
import re
import subprocess
import sys

from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def main():
    out = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else os.path.join(ROOT, ".tmp", "shots"))
    os.makedirs(out, exist_ok=True)
    env = dict(os.environ, PIXELR_SHOTS=out)
    subprocess.run(["cargo", "test", "--quiet", "picture_"], cwd=ROOT, env=env, check=True, stdout=subprocess.DEVNULL)
    for raw in glob.glob(os.path.join(out, "*.raw")):
        name, w, h = re.match(r"(.+)-(\d+)x(\d+)\.raw", os.path.basename(raw)).groups()
        with open(raw, "rb") as f:
            Image.frombytes("RGBA", (int(w), int(h)), f.read(), "raw", "BGRA").convert("RGB").save(os.path.join(out, name + ".png"))
        os.remove(raw)
        print(name)


if __name__ == "__main__":
    main()
