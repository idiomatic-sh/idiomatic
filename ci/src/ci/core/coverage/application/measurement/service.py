from dataclasses import dataclass

from ci.core.coverage.domain.requests.types import Measurement
from ci.core.coverage.outbound.measurement.interface import MeasurementOutboundPort
from ci.kernel.packages.interface import PackagesOutboundPort
from ci.kernel.packages.types import Scope


@dataclass(frozen=True, slots=True)
class Service:
    provider: MeasurementOutboundPort
    packages: PackagesOutboundPort

    def execute(self, request: Measurement) -> int:
        selected = self.packages.select(Scope(request.scope, None))
        if not selected:
            raise ValueError("mandatory package selection is empty")
        return self.provider.run(request, selected)
