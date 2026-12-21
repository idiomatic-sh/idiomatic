"""The `smoke` step's port: what every adapter of the step does."""

from __future__ import annotations

import typing

from .types import InstalledArtifacts

if typing.TYPE_CHECKING:
    from pathlib import Path

    from ci.core.release.domain.publish.types import Product


class SmokeOutboundPort(typing.Protocol):
    """The `smoke` step, done one way per registry: the built packages installed as a user installs them and the command run.
    Packaging checks run separately."""

    def smoke(self, product: Product, artifacts: InstalledArtifacts, into: Path) -> None:
        """Proves the registry's packages of `product`; raises when one does not install or
        run as it must."""
        ...
