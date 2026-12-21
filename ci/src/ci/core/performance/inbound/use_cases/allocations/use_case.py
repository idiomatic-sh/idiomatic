from dataclasses import dataclass

from ci.core.performance.application.allocations.interface import ServicePort
from ci.core.performance.domain.requests.types import Allocations


@dataclass(frozen=True, slots=True)
class UseCase:
    service: ServicePort

    def run(self, request: Allocations) -> int:
        status = self.service.execute(request)
        return status if status >= 0 else 128 - status
