from __future__ import annotations

from ci.core.release.outbound.references.interface import ReferencesOutboundPort


class FakeTags(ReferencesOutboundPort):
    """Maps `(product, commit)` to a tag."""

    def __init__(self, mapping: dict[tuple[str, str], str]) -> None:
        self.mapping = mapping

    def tag_for_commit(self, product: str, commit: str) -> str | None:
        return self.mapping.get((product, commit))
