from dataclasses import dataclass

from ci.core.performance.domain.requests.types import Allocations
from ci.core.performance.outbound.allocations.interface import AllocationsOutboundPort


@dataclass(frozen=True, slots=True)
class Service:
    provider: AllocationsOutboundPort

    def execute(self, request: Allocations) -> int:
        return self.provider.run(request)
