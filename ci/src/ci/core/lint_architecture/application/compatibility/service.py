from dataclasses import dataclass

from ci.core.lint_architecture.domain.requests.types import Compatibility
from ci.core.lint_architecture.outbound.compatibility.interface import (
    CompatibilityOutboundPort,
)


@dataclass(frozen=True, slots=True)
class Service:
    provider: CompatibilityOutboundPort

    def execute(self, request: Compatibility) -> int:
        return self.provider.run(request)
