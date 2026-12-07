"""The `diff` step's port: what every adapter of the step does."""

from __future__ import annotations

import typing


class Diff(typing.Protocol):
    """The `diff` step, done one way per adapter: the paths changed in an event."""

    def paths(self, base: str, head: str, *, merge_base: bool) -> tuple[str, ...]:
        """Added, changed and removed paths between two commits, optionally comparing head to their merge base."""
        ...
