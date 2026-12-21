from typing import Protocol

from ci.core.performance.domain.requests.types import Benches
from ci.kernel.packages.types import PackagesResult

from .types import ExitStatus


class BenchesOutboundPort(Protocol):
    def run(self, request: Benches, packages: PackagesResult) -> ExitStatus:
        """Run benches and preserve the child exit status."""
        ...
