"""The `build` step done through Cargo: the crate is its own package."""

from __future__ import annotations

from pathlib import Path

from ci.core.release.domain.publish.types import SHARED, Artifact, Product
from ci.core.release.outbound.build.interface import BuildOutboundPort as Build
from ci.kernel.products.domain.types import manifest_directory


class CargoAdapter(Build):
    """`build` through Cargo: crates.io takes the crate's source, the same for every target,
    so one manifest selects the SDK workspace or command line crate."""

    def __init__(self, root: Path) -> None:
        self.root = root

    def build(self, product: Product, scope: str, into: Path) -> list[Artifact]:
        if scope != SHARED:
            return []
        workspace = self.root / manifest_directory(product.name)
        return [Artifact("cargo", workspace if product.command is None else workspace / "cli", SHARED)]
