"""The `diff` step's port: what every adapter of the step does."""

from __future__ import annotations

import typing


class Diff(typing.Protocol):
    """The `diff` step, done one way per adapter: changed paths and pending releases."""

    def paths(self, base: str = "", *, push: bool = False) -> tuple[str, ...]:
        """Changes against the previous push SHA or the merge base of the PR branch, relative to the repository root."""
        ...

    def pending_versions(self) -> frozenset[str]:
        """The products whose current workspace version lacks a release tag."""
        ...
