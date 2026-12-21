from dataclasses import dataclass

from ci.core.security.domain.requests.types import Audit
from ci.kernel.suites.interface import SuitesOutboundPort


@dataclass(frozen=True, slots=True)
class Service:
    provider: SuitesOutboundPort

    def execute(self, request: Audit) -> int:
        return self.provider.run(request).status
