from dataclasses import dataclass

from ci.core.unit_test.domain.requests.types import Tests
from ci.kernel.suites.interface import SuitesOutboundPort


@dataclass(frozen=True, slots=True)
class Service:
    provider: SuitesOutboundPort

    def execute(self, request: Tests) -> int:
        return self.provider.run(request).status
