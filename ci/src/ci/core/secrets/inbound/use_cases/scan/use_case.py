from dataclasses import dataclass

from ci.core.secrets.application.scan.interface import ServicePort
from ci.core.secrets.domain.requests.types import Scan


@dataclass(frozen=True, slots=True)
class UseCase:
    service: ServicePort

    def run(self, request: Scan) -> int:
        status = self.service.execute(request)
        return status if status >= 0 else 128 - status
