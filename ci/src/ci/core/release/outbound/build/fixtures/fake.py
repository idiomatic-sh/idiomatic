from __future__ import annotations

from pathlib import Path
from typing import Protocol

from ci.core.release.domain.publish.types import Artifact, Product
from ci.core.release.outbound.build.interface import BuildOutboundPort


class Journal(Protocol):
    calls: list[tuple]


class FakeBuild(BuildOutboundPort):
    """Builds one package for a target and one for what every target shares, in declaration order."""

    def __init__(self, registry: str, journal: Journal) -> None:
        self.registry = registry
        self.journal = journal

    def build(self, product: Product, scope: str, into: Path) -> list[Artifact]:
        self.journal.calls.append(("build", self.registry, product.name, scope))
        return [Artifact(self.registry, into / f"{product.name}-{scope}", scope)]
