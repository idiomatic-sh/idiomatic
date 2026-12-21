from dataclasses import dataclass

from ci.core.performance.domain.requests.types import Benchmarks
from ci.kernel.suites.interface import SuitesOutboundPort


@dataclass(frozen=True, slots=True)
class Service:
    provider: SuitesOutboundPort

    def execute(self, request: Benchmarks) -> int:
        return self.provider.run(request).status
