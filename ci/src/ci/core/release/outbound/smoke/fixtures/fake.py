from __future__ import annotations

from pathlib import Path
from typing import Protocol

from ci.core.release.domain.publish.types import Artifact, Product
from ci.core.release.outbound.smoke.interface import SmokeOutboundPort


class Journal(Protocol):
    calls: list[tuple]


class FakeSmoke(SmokeOutboundPort):
    def __init__(self, registry: str, journal: Journal, fails: bool = False) -> None:
        self.registry = registry
        self.journal = journal
        self.fails = fails

    def smoke(self, product: Product, artifacts: list[Artifact], into: Path) -> None:
        self.journal.calls.append(("smoke", self.registry, product.name, len(artifacts)))
        if self.fails:
            raise RuntimeError(f"{self.registry} does not install")
