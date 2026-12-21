from dataclasses import dataclass, field

from ci.core.performance.domain.requests.types import Allocations

from ..interface import AllocationsOutboundPort
from ..types import ExitStatus


@dataclass
class FakeAllocations(AllocationsOutboundPort):
    status: ExitStatus
    calls: list[Allocations] = field(default_factory=list)

    def run(self, request: Allocations) -> ExitStatus:
        self.calls.append(request)
        return self.status
