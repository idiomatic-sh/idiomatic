"""The `tags` step's port: what every adapter of the step does."""

from __future__ import annotations

import typing


class Tags(typing.Protocol):
    """The `tags` step, done one way per adapter."""

    def tag_for_commit(self, product: str, commit: str) -> str | None:
        """The release tag `idiomatic-sh-<product>-v*` pointing to `commit`, or None when none exists."""
        ...
