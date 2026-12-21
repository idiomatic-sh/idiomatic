from dataclasses import dataclass

from ci.core.performance.domain.requests.types import Timings
from ci.core.performance.outbound.timings.interface import TimingsOutboundPort


@dataclass(frozen=True, slots=True)
class Service:
    provider: TimingsOutboundPort

    def execute(self, request: Timings) -> int:
        return self.provider.run(request)
