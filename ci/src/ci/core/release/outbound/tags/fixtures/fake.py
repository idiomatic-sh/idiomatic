from __future__ import annotations

from typing import Protocol

from ci.core.release.outbound.tags.interface import TagsOutboundPort
from ci.kernel.products.domain.types import tag


class Journal(Protocol):
    calls: list[tuple]


UNCHANGED = {"ryo": "0.1.1", "tastemaker": "0.1.0", "asymptote": "0.1.1"}


class FakeTags(TagsOutboundPort):
    """The tags that exist; by default every `UNCHANGED` version's, released before."""

    def __init__(self, journal: Journal, existing: set[str] | None = None) -> None:
        self.journal = journal
        self.existing = (
            {tag(product, version) for product, version in UNCHANGED.items()} if existing is None else existing
        )

    def exists(self, tag: str) -> bool:
        self.journal.calls.append(("exists", tag))
        return tag in self.existing

    def create(self, tag: str, revision: str) -> None:
        self.journal.calls.append(("create", tag, revision))
        self.existing.add(tag)
