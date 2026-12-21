from __future__ import annotations

from typing import Protocol

from ci.core.release.domain.publish.types import Artifact, Product
from ci.core.release.outbound.publish.interface import PublishOutboundPort


class Journal(Protocol):
    calls: list[tuple]


class FakePublish(PublishOutboundPort):
    def __init__(self, registry: str, journal: Journal) -> None:
        self.registry = registry
        self.journal = journal

    def publish(self, product: Product, artifact: Artifact, dry_run: bool) -> None:
        self.journal.calls.append(("publish", self.registry, product.name, artifact.scope, dry_run))
