from typing import Protocol

from ci.core.coverage.domain.requests.types import Measurement
from ci.kernel.packages.types import PackagesResult

from .types import ExitStatus


class MeasurementOutboundPort(Protocol):
    def run(self, request: Measurement, packages: PackagesResult) -> ExitStatus:
        """Run measurement and preserve the child exit status."""
        ...
