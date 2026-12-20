"""The `diff` step's port: what every adapter of the step does."""

from __future__ import annotations

import typing


class Diff(typing.Protocol):
    """The `diff` step, done one way per adapter: changed paths."""

    def paths(self, base: str = "") -> tuple[str, ...]:
        """Changes against the merge base of the PR branch, relative to the repository root."""
        ...
