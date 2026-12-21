from __future__ import annotations

import os
from collections.abc import Mapping

from ..domain.types import ChangedPath, DiffRange
from ..errors import DiffError
from ..interface import DiffOutboundPort
from ..types import DiffResult


class FakeDiff(DiffOutboundPort):
    """Compare in-memory file contents by revision."""

    def __init__(self, trees: Mapping[str, Mapping[str, bytes]]) -> None:
        self._trees = {name: dict(files) for name, files in trees.items()}

    def diff(self, revisions: DiffRange) -> DiffResult:
        try:
            base = self._trees[revisions.base]
            head = self._trees[revisions.head]
        except KeyError as error:
            raise DiffError(f"Unknown revision {error.args[0]}") from error

        changed = (name for name in base.keys() | head.keys() if base.get(name) != head.get(name))
        return DiffResult(tuple(ChangedPath(name) for name in sorted(changed, key=os.fsencode)))

    def branch_changes(self, revisions: DiffRange) -> tuple[tuple[str, str], ...]:
        """The base fixture represents the common ancestor."""
        changed = self.diff(revisions)
        return tuple(
            (
                "A"
                if name.value not in self._trees[revisions.base]
                else "D"
                if name.value not in self._trees[revisions.head]
                else "M",
                name.value,
            )
            for name in changed.paths
        )
