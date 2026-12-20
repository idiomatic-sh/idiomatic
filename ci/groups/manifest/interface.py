"""The `manifest` step's port: what every adapter of the step does."""

from __future__ import annotations

import typing


class Manifest(typing.Protocol):
    """The `manifest` step, done one way per adapter: the groups a product's tools declare and whether it exposes an SDK API."""

    def groups(self, product: str) -> frozenset[str] | None:
        """The groups the tools of `projects/<product>/asymptote.toml` declare, or None when the product has no such file."""
        ...

    def tools(self, product: str, group: str) -> tuple[str, ...]:
        """The tool ids of one group in manifest order."""
        ...

    def api_package(self, product: str) -> str | None:
        """The Cargo package named by `[workspace.metadata.api]`, if declared."""
        ...
