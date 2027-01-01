"""The `registry` step's port: query published package versions, availability, and registered identities."""

from __future__ import annotations

import typing

from .types import PublishedCrate


class RegistryOutboundPort(typing.Protocol):
    """The `registry` step, done one way per adapter: query occupied versions, dependency availability, and identities."""

    def published_crates(self, product: str, revision: str, version: str) -> tuple[PublishedCrate, ...]:
        """Return every owned publishable package of `product` at `revision` already occupied at `version`."""
        ...

    def version_published(self, package: str, version: str) -> bool:
        """Whether the registry already holds `package` at `version` (even if yanked, which blocks re-publishing)."""
        ...

    def version_available(self, package: str, version: str) -> bool:
        """Whether `package` at `version` exists on the registry and is not yanked (usable as a dependency)."""
        ...

    def package_registered(self, package: str) -> bool:
        """Whether the registry already holds an exact package identity named `package`."""
        ...
