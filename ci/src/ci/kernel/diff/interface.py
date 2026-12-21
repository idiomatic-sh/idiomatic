from __future__ import annotations

from typing import Protocol

from .domain.types import DiffRange
from .types import DiffResult


class DiffOutboundPort(Protocol):
    def branch_changes(self, revisions: DiffRange) -> tuple[tuple[str, str], ...]:
        """Return status and relative path since the merge base."""
        ...

    def diff(self, revisions: DiffRange) -> DiffResult:
        """Compare two trees, reporting both ends of a rename.

        Raise DiffError if either revision or the repository is unavailable.
        """
        ...
