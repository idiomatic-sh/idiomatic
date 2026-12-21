from dataclasses import dataclass

from ci.core.coverage.domain.requests.types import Thresholds
from ci.kernel.suites.interface import SuitesOutboundPort


@dataclass(frozen=True, slots=True)
class Service:
    provider: SuitesOutboundPort

    def execute(self, request: Thresholds) -> int:
        return self.provider.run(request).status
