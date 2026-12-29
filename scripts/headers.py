"""Puts PixelR's note at the top of every code file, or says which one lacks it.

    python scripts/headers.py            writes what is missing
    python scripts/headers.py --check    only looks, and fails when one is missing
"""
import os
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
LINES = [
    "PixelR, https://github.com/Rover1218/PixelR",
    "Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.",
    "Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.",
]
# What begins a comment, by the end of the name.
MARKS = {".rs": "//", ".py": "#", ".ps1": "#", ".yml": "#", ".toml": "#", ".rc": "//"}
WHERE = ["src", "scripts", "res", ".github"]
ALONE = ["build.rs", "Cargo.toml", ".cargo/config.toml"]


def files():
    for one in ALONE:
        yield os.path.join(ROOT, one)
    for folder in WHERE:
        for at, _, names in os.walk(os.path.join(ROOT, folder)):
            for name in names:
                if os.path.splitext(name)[1] in MARKS:
                    yield os.path.join(at, name)


def main():
    missing = []
    for path in sorted(files()):
        mark = MARKS[os.path.splitext(path)[1]]
        with open(path, encoding="utf-8", newline="") as f:
            text = f.read()
        if LINES[0] in text[:400]:
            continue
        missing.append(os.path.relpath(path, ROOT))
        if "--check" not in sys.argv:
            end = "\r\n" if "\r\n" in text else "\n"
            note = "".join(f"{mark} {line}{end}" for line in LINES)
            with open(path, "w", encoding="utf-8", newline="") as f:
                f.write(note + end + text)
    for one in missing:
        print(one)
    if missing and "--check" in sys.argv:
        sys.exit("These lack PixelR's note: python scripts/headers.py writes it.")


if __name__ == "__main__":
    main()
