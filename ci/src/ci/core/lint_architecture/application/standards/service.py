from dataclasses import dataclass

from ci.core.lint_architecture.domain.requests.types import Standards
from ci.kernel.suites.interface import SuitesOutboundPort


@dataclass(frozen=True, slots=True)
class Service:
    provider: SuitesOutboundPort

    def execute(self, request: Standards) -> int:
        return self.provider.run(request).status
