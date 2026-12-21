from dataclasses import dataclass

from ci.core.mutation_test.domain.requests.types import Mutations
from ci.kernel.suites.interface import SuitesOutboundPort


@dataclass(frozen=True, slots=True)
class Service:
    provider: SuitesOutboundPort

    def execute(self, request: Mutations) -> int:
        return self.provider.run(request).status
