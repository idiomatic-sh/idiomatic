from dataclasses import dataclass, field

from ci.core.performance.domain.requests.types import Timings

from ..interface import TimingsOutboundPort
from ..types import ExitStatus


@dataclass
class FakeTimings(TimingsOutboundPort):
    status: ExitStatus
    calls: list[Timings] = field(default_factory=list)

    def run(self, request: Timings) -> ExitStatus:
        self.calls.append(request)
        return self.status
