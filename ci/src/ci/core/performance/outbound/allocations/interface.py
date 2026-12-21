from typing import Protocol

from ci.core.performance.domain.requests.types import Allocations

from .types import ExitStatus


class AllocationsOutboundPort(Protocol):
    def run(self, request: Allocations) -> ExitStatus:
        """Run allocations and preserve the child exit status."""
        ...
