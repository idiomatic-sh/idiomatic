"""The `verification` step's port: what every adapter of the step does."""

from __future__ import annotations

import typing


class Verification(typing.Protocol):
    """The `verification` step, done one way per adapter."""

    def products(self, revision: str, *, require_tip: bool = False) -> frozenset[str]:
        """Products verified at this main commit or its merged PR. New tags require the current tip."""
        ...
