"""The `manifest` step done through file."""

from __future__ import annotations

import os
from pathlib import Path

import tomllib
from ci.core.changed_scope.outbound.manifest.interface import (
    ManifestOutboundPort as Manifest,
)
from ci.kernel.products.domain.types import PRODUCTS


def _package_flag(run: list[str]) -> str | None:
    for index, arg in enumerate(run):
        if arg in ("-p", "--package") and index + 1 < len(run):
            return run[index + 1]
    return None


class FileAdapter(Manifest):
    """`manifest` through file: reads `projects/<product>/asymptote.toml` for cross-product targets and per-crate tools."""

    def __init__(self, root: Path) -> None:
        self.root = root

    def _tools(self, product: str) -> list[dict]:
        directory = self.root / "projects" / product
        manifest = tomllib.loads((directory / "asymptote.toml").read_text(encoding="utf-8"))
        return list(manifest.get("tools", []))

    def named(self, product: str) -> frozenset[str]:
        directory = self.root / "projects" / product
        found = set()
        for tool in self._tools(product):
            target = tool.get("target")
            if not target:
                continue
            literal = target.split("*")[0].split("?")[0].split("[")[0] or "."
            parts = Path(os.path.relpath(os.path.normpath(directory / literal), self.root)).parts
            if len(parts) > 1 and parts[0] == "projects" and parts[1] in PRODUCTS and parts[1] != product:
                found.add(parts[1])
        return frozenset(found)

    def crates(self, product: str) -> tuple[tuple[str, str], ...]:
        found: list[tuple[str, str]] = []
        seen: set[str] = set()
        for tool in self._tools(product):
            groups = tool.get("groups") or []
            if "crate-test" not in groups:
                continue
            crate_group = next((group for group in groups if group.startswith("crate/")), None)
            pkg = _package_flag(tool.get("run") or [])
            if crate_group is None or pkg is None:
                continue
            short = crate_group.removeprefix("crate/")
            if short in seen:
                raise ValueError(f"projects/{product}/asymptote.toml declares duplicate crate-test group crate/{short}")
            seen.add(short)
            found.append((short, pkg))
        return tuple(found)

    def lock_crates(self, product: str) -> frozenset[str]:
        found: set[str] = set()
        for tool in self._tools(product):
            if tool.get("output") not in ("sarif", "bmf"):
                continue
            for group in tool.get("groups") or []:
                if group.startswith("crate/"):
                    found.add(group.removeprefix("crate/"))
        return frozenset(found)
