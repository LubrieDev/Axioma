#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Copies interface icons from a checkout of the Design system.

Usage: python3 scripts/update-icons.py [--from ../Design] [name ...]

Refreshes every icon already in the app, plus the ones named: the SVG goes to
artwork/icons and the vector, at Axioma's nominal size, to the app's drawables.
"""
import argparse
import shutil
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DRAWABLES = ROOT / "app/src/main/res/drawable"
ARTWORK = ROOT / "artwork/icons"
SIZE = {'android:width="28dp"': 'android:width="34dp"', 'android:height="24dp"': 'android:height="29.143dp"'}


def vector(source):
    text = source.read_text()
    for old, new in SIZE.items():
        if text.count(old) != 1:
            raise SystemExit(f"{source}: expected {old}")
        text = text.replace(old, new)
    return text


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--from", dest="design", type=Path, default=ROOT.parent / "Design")
    parser.add_argument("names", nargs="*")
    options = parser.parse_args()
    icons = options.design / "icons"

    missing = [name for name in options.names if not (icons / f"svg/{name}.svg").exists()]
    if missing or not icons.is_dir():
        sys.exit(f"Not in {icons}: {', '.join(missing) or 'no icons'}")
    used = {file.stem.removeprefix("ic_") for file in DRAWABLES.glob("ic_*.xml")} | set(options.names)
    packaged = sorted(name for name in used if (icons / f"svg/{name}.svg").exists())
    for name in packaged:
        (DRAWABLES / f"ic_{name}.xml").write_text(vector(icons / f"android/ic_{name}.xml"))
        shutil.copyfile(icons / f"svg/{name}.svg", ARTWORK / f"{name}.svg")
    print(f"{len(packaged)} icons")


if __name__ == "__main__":
    main()
