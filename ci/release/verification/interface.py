"""The `verification` step's port: what every adapter of the step does."""

from __future__ import annotations

import typing


class Verification(typing.Protocol):
    """The `verification` step, done one way per adapter."""

    def products(self, revision: str, run_id: int | None = None) -> frozenset[str]:
        """Products verified on main. A specified run requires a successful gate and an explicit verdict, even when empty."""
        ...
