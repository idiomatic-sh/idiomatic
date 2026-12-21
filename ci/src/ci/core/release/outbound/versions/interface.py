"""The `manifest` step's port: what every adapter of the step does."""

from __future__ import annotations

import typing

from .types import Version


class VersionsOutboundPort(typing.Protocol):
    """The `manifest` step, done one way per adapter: a product's workspace version at a commit."""

    def version(self, product: str, revision: str) -> Version:
        """The workspace version at this revision, or None when no version is declared."""
        ...
