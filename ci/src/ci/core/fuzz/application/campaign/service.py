from dataclasses import dataclass

from ci.core.fuzz.domain.requests.types import Campaign
from ci.kernel.suites.interface import SuitesOutboundPort


@dataclass(frozen=True, slots=True)
class Service:
    provider: SuitesOutboundPort

    def execute(self, request: Campaign) -> int:
        return self.provider.run(request).status
