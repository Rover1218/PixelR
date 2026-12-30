# PixelR, https://github.com/Rover1218/PixelR
# Copyright 2026 Rover1218 and the PixelR contributors. Licensed under Apache-2.0.
# Building something with this? Please say that it comes from PixelR, and keep the NOTICE file.

"""Collects the licences of every library PixelR is built with into THIRD-PARTY-LICENSES.txt.

    python scripts/licences.py
"""
import collections
import hashlib
import json
import os
import subprocess

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TARGET = "x86_64-pc-windows-msvc"


def used(meta):
    """The packages that end up in the program: not those only needed to build or test it."""
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    seen, todo = set(), [meta["resolve"]["root"]]
    while todo:
        one = todo.pop()
        if one in seen:
            continue
        seen.add(one)
        todo += [d["pkg"] for d in nodes[one]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
    return [p for p in meta["packages"] if p["id"] in seen and p["id"] != meta["resolve"]["root"]]


def main():
    # The library for other programs' file windows is built by itself, and comes along.
    both = {}
    for folder in (ROOT, os.path.join(ROOT, "dialog")):
        out = subprocess.run(["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", TARGET], cwd=folder, capture_output=True, check=True).stdout
        both.update({(p["name"], p["version"]): p for p in used(json.loads(out))})
    texts, whose, table = {}, collections.defaultdict(list), []
    for p in (both[k] for k in sorted(both)):
        name = f"{p['name']} {p['version']}"
        table.append(f"{name}  ({p['license'] or 'see below'})  {p['repository'] or ''}".rstrip())
        folder = os.path.dirname(p["manifest_path"])
        for f in sorted(os.listdir(folder)):
            if f.lower().startswith(("licen", "copying", "notice", "unlicense", "copyright")) and os.path.isfile(os.path.join(folder, f)):
                with open(os.path.join(folder, f), encoding="utf-8", errors="replace") as t:
                    text = "\n".join(line.rstrip() for line in t.read().strip().splitlines())
                key = hashlib.sha256(" ".join(text.split()).encode()).hexdigest()
                texts[key] = text
                whose[key].append(name)
    line = "=" * 78
    parts = ["PixelR is built with these libraries. Thank you to everyone who wrote them.\n", "\n".join(table)]
    for key, names in sorted(whose.items(), key=lambda w: (-len(w[1]), w[1])):
        parts.append(f"{line}\n{', '.join(names)}\n{line}\n\n{texts[key]}")
    with open(os.path.join(ROOT, "THIRD-PARTY-LICENSES.txt"), "w", encoding="utf-8", newline="\n") as f:
        f.write("\n\n".join(parts) + "\n")
    print(len(table), "libraries,", len(texts), "texts")


if __name__ == "__main__":
    main()
