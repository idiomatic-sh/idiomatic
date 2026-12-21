from dataclasses import dataclass, field

from ci.core.coverage.domain.requests.types import Measurement
from ci.kernel.packages.types import PackagesResult

from ..interface import MeasurementOutboundPort
from ..types import ExitStatus


@dataclass
class FakeMeasurement(MeasurementOutboundPort):
    status: ExitStatus
    calls: list[tuple[Measurement, PackagesResult]] = field(default_factory=list)

    def run(self, request: Measurement, packages: PackagesResult) -> ExitStatus:
        self.calls.append((request, packages))
        return self.status
