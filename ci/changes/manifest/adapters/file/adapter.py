"""The `manifest` step done through file."""

from __future__ import annotations

import os
import tomllib
from pathlib import Path

from ci.changes.manifest.interface import Manifest
from ci.tag.use_case import PRODUCTS


class FileManifest(Manifest):
    """`manifest` through file: the product's asymptote.toml as the checkout holds it, checking each tool's optional `target`
    glob for cross-product references (`../<other-product>/...`)."""

    def __init__(self, root: Path) -> None:
        self.root = root

    def named(self, product: str) -> frozenset[str]:
        directory = self.root / "projects" / product
        manifest = tomllib.loads((directory / "asymptote.toml").read_text(encoding="utf-8"))
        found = set()
        for tool in manifest.get("tools", []):
            target = tool.get("target")
            if not target:
                continue
            literal = target.split("*")[0].split("?")[0].split("[")[0] or "."
            parts = Path(os.path.relpath(os.path.normpath(directory / literal), self.root)).parts
            if len(parts) > 1 and parts[0] == "projects" and parts[1] in PRODUCTS and parts[1] != product:
                found.add(parts[1])
        return frozenset(found)
