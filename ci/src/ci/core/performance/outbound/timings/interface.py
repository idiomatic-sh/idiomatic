from typing import Protocol

from ci.core.performance.domain.requests.types import Timings

from .types import ExitStatus


class TimingsOutboundPort(Protocol):
    def run(self, request: Timings) -> ExitStatus:
        """Run timings and preserve the child exit status."""
        ...
