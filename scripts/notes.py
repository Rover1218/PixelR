# PixelR, https://github.com/Rover1218/PixelR
# Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
# Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

"""Prints what CHANGELOG.md says about one version, for its release.

    python scripts/notes.py 0.1.0
    python scripts/notes.py --version      only the version in Cargo.toml
"""
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def read(name):
    with open(os.path.join(ROOT, name), encoding="utf-8") as f:
        return f.read()


def version(cargo):
    return re.search(r'(?m)^version = "(\d+\.\d+\.\d+)"', cargo).group(1)


def notes(changelog, wanted):
    """The lines under "## 0.1.0 (...)", up to the next version."""
    parts = re.split(r"(?m)^## ", changelog)
    for part in parts[1:]:
        title, _, text = part.partition("\n")
        if title.split(" ")[0] == wanted and text.strip():
            return text.strip()
    return None


def main():
    if sys.argv[1:] == ["--version"]:
        print(version(read("Cargo.toml")))
        return
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    found = notes(read("CHANGELOG.md"), sys.argv[1])
    if not found:
        sys.exit(f"CHANGELOG.md says nothing about {sys.argv[1]}.")
    sys.stdout.reconfigure(encoding="utf-8")
    print(found)


if __name__ == "__main__":
    main()
