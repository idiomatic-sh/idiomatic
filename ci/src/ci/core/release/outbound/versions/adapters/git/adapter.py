"""The `manifest` step done through git."""

from __future__ import annotations

import subprocess
import tomllib
from pathlib import Path

from ci.core.release.outbound.versions.interface import VersionsOutboundPort as Manifest
from ci.kernel.products.domain.types import STANDALONE_CRATES, manifest_directory


class GitAdapter(Manifest):
    """`manifest` through git: the product's Cargo.toml as `git show` reads it at the commit."""

    def __init__(self, root: Path) -> None:
        self.root = root

    def version(self, product: str, revision: str) -> str | None:
        shown = subprocess.run(
            ["git", "show", f"{revision}:{manifest_directory(product)}/Cargo.toml"],
            cwd=self.root,
            check=False,
            capture_output=True,
            text=True,
            encoding="utf-8",
        )
        if shown.returncode != 0:
            return None
        parsed = tomllib.loads(shown.stdout)
        if product in STANDALONE_CRATES:
            return parsed.get("package", {}).get("version")
        return parsed.get("workspace", {}).get("package", {}).get("version")
