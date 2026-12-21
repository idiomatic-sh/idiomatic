from dataclasses import dataclass

from ci.core.security.domain.requests.types import Dependencies
from ci.core.security.outbound.dependencies.interface import DependenciesOutboundPort


@dataclass(frozen=True, slots=True)
class Service:
    provider: DependenciesOutboundPort

    def execute(self, request: Dependencies) -> int:
        return self.provider.run(request)
