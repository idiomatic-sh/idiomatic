from dataclasses import dataclass, field

from ci.core.secrets.domain.requests.types import Scan

from ..interface import ScanOutboundPort
from ..types import ExitStatus


@dataclass
class FakeScan(ScanOutboundPort):
    status: ExitStatus
    calls: list[Scan] = field(default_factory=list)

    def run(self, request: Scan) -> ExitStatus:
        self.calls.append(request)
        return self.status
