"""The `manifest` step's port: what every adapter of the step does."""

from __future__ import annotations

import typing

from .types import Groups


class SuitesOutboundPort(typing.Protocol):
    """The `manifest` step, done one way per adapter: the groups a product's tools declare and whether it exposes an SDK API."""

    def groups(self, product: str) -> Groups:
        """The groups declared in the suite manifest, or None when the product has no such file."""
        ...

    def tools(self, product: str, group: str) -> tuple[str, ...]:
        """The tool ids of one group in manifest order."""
        ...

    def api_package(self, product: str) -> str | None:
        """The package named by `[workspace.metadata.api]`, if declared."""
        ...
