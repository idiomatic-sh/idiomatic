from typing import Protocol

from .types import Crates


class ManifestOutboundPort(Protocol):
    """The verification dependencies and crate selections declared by a product."""

    def named(self, product: str) -> frozenset[str]:
        """Other products whose files are explicitly targeted by a verification suite."""
        ...

    def crates(self, product: str) -> Crates:
        """Pairs of short crate names and package names in manifest order."""
        ...

    def lock_crates(self, product: str) -> frozenset[str]:
        """Crates whose checks read operation locks."""
        ...
