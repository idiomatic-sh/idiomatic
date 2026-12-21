from __future__ import annotations

from typing import Protocol

from ci.core.release.outbound.versions.interface import VersionsOutboundPort


class Journal(Protocol):
    calls: list[tuple]


class FakeManifest(VersionsOutboundPort):
    """Each product's version per revision; a product missing from a revision has none there."""

    def __init__(self, journal: Journal, versions: dict[str, dict[str, str]]) -> None:
        self.journal = journal
        self.versions = versions

    def version(self, product: str, revision: str) -> str | None:
        self.journal.calls.append(("version", product, revision))
        return self.versions.get(revision, {}).get(product)
