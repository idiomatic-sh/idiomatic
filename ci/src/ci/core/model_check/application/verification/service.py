from dataclasses import dataclass

from ci.core.model_check.domain.requests.types import Verification
from ci.kernel.suites.interface import SuitesOutboundPort


@dataclass(frozen=True, slots=True)
class Service:
    provider: SuitesOutboundPort

    def execute(self, request: Verification) -> int:
        return self.provider.run(request).status
