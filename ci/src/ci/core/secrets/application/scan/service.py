from dataclasses import dataclass

from ci.core.secrets.domain.requests.types import Scan
from ci.core.secrets.outbound.scan.interface import ScanOutboundPort


@dataclass(frozen=True, slots=True)
class Service:
    provider: ScanOutboundPort

    def execute(self, request: Scan) -> int:
        return self.provider.run(request)
