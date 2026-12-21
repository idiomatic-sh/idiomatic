"""The `manifest` step done through file."""

from __future__ import annotations

from pathlib import Path

import tomllib
from ci.core.changed_scope.outbound.suites.interface import (
    SuitesOutboundPort as Manifest,
)


class FileAdapter(Manifest):
    """`manifest` through file: the product's asymptote.toml and Cargo.toml as the checkout holds them."""

    def __init__(self, root: Path) -> None:
        self.root = root

    def groups(self, product: str) -> frozenset[str] | None:
        manifest = self.root / "projects" / product / "asymptote.toml"
        if not manifest.is_file():
            return None
        return frozenset(
            _concept(group)
            for tool in tomllib.loads(manifest.read_text(encoding="utf-8")).get("tools", [])
            for group in tool.get("groups", ())
        )

    def tools(self, product: str, group: str) -> tuple[str, ...]:
        manifest = self.root / "projects" / product / "asymptote.toml"
        tools = tomllib.loads(manifest.read_text(encoding="utf-8"))["tools"]
        return tuple(
            _concept(tool["id"]) for tool in tools if any(_concept(name) == group for name in tool.get("groups", ()))
        )

    def api_package(self, product: str) -> str | None:
        cargo = self.root / "projects" / product / "Cargo.toml"
        if not cargo.is_file():
            return None
        api = tomllib.loads(cargo.read_text(encoding="utf-8")).get("workspace", {}).get("metadata", {}).get("api", {})
        return api.get("package")


def _concept(name: str) -> str:
    group, slash, target = name.partition("/")
    concepts = {
        "linux-check": "documentation",
        "mutants": "mutations",
        "clippy": "diagnostics",
        "clippy-all": "diagnostics-all",
        "hack": "feature-matrix",
        "dylint": "architecture-rules",
    }
    return concepts.get(group, group) + slash + target
