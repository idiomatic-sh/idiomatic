#!/usr/bin/env python3
"""Scan snapshot files (*.stderr, *.snap) for machine-specific absolute paths.

Tastemaker's `no-machine-paths-shipped` rule covers parsed source/doc/data formats
(Rust, TOML, JSON, Markdown) but cannot inspect unparsed snapshot text files such
as trybuild `*.stderr` or `*.snap` snapshots. Run this check in CI alongside
`contract_listings_test.py` so machine paths never leak into committed snapshots.
"""

from __future__ import annotations

import pathlib
import re
import sys

MACHINE_PATH_RE = re.compile(r"(?:^|[\s`(=:'\"])(/(?:workspaces|tmp|home|Users)(?:/|\b))")
SKIP_DIRS = {".git", "target", "node_modules", ".venv", "__pycache__"}
SUFFIXES = {".stderr", ".snap"}


def scan(root: pathlib.Path) -> list[tuple[pathlib.Path, int, str]]:
    hits: list[tuple[pathlib.Path, int, str]] = []
    for path in sorted(root.rglob("*")):
        if path.suffix not in SUFFIXES or not path.is_file():
            continue
        if any(part in SKIP_DIRS for part in path.parts):
            continue
        text = path.read_text(encoding="utf-8", errors="replace")
        for lineno, line in enumerate(text.splitlines(), 1):
            if MACHINE_PATH_RE.search(line):
                hits.append((path.relative_to(root), lineno, line.strip()))
    return hits


def main(argv: list[str]) -> int:
    root = pathlib.Path(argv[1]).resolve() if len(argv) > 1 else pathlib.Path.cwd().resolve()
    hits = scan(root)
    if hits:
        for rel, lineno, line in hits:
            print(f"{rel}:{lineno}: machine-specific path in snapshot: {line}")
        return 1
    print(f"check-snapshot-paths: 0 machine paths found under {root.name}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
