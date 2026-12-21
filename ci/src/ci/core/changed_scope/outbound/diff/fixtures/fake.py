from __future__ import annotations

from ci.core.changed_scope.outbound.diff.interface import DiffOutboundPort


class FakeDiff(DiffOutboundPort):
    """The paths the pull request changes."""

    def __init__(self, paths: tuple[str, ...]) -> None:
        self.changed = paths
        self.seen_bases: list[str] = []

    def paths(self, base: str = "") -> tuple[str, ...]:
        self.seen_bases.append(base)
        return self.changed
