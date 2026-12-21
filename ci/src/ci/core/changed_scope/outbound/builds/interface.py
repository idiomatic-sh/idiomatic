"""The `builds` step's port: what every adapter of the step does."""

from __future__ import annotations

import typing

from .types import WorkspaceCrates


class BuildsOutboundPort(typing.Protocol):
    """The `builds` step, done one way per adapter: the other products whose tree a product builds against, and its workspace crate graph."""

    def built_on(self, product: str) -> frozenset[str]:
        """Products used as local dependencies."""
        ...

    def crate_graph(self, product: str) -> WorkspaceCrates:
        """Workspace members, reverse dependencies and local path dependents."""
        ...

    def msrv(self, product: str) -> str:
        """The workspace Rust version inherited by workspace members."""
        ...
