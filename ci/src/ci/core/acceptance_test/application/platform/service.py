from dataclasses import dataclass

from ci.core.acceptance_test.domain.requests.types import Platform
from ci.kernel.suites.interface import SuitesOutboundPort


@dataclass(frozen=True, slots=True)
class Service:
    provider: SuitesOutboundPort

    def execute(self, request: Platform) -> int:
        return self.provider.run(request).status
