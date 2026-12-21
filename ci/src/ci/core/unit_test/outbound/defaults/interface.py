from typing import Protocol

from ci.kernel.packages.types import PackagesResult

from .types import Defaults


class DefaultsOutboundPort(Protocol):
    def run(self, request: Defaults, packages: PackagesResult) -> int:
        """Run the selected packages with their default features."""
        ...
