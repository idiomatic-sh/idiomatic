from dataclasses import dataclass

from ci.core.performance.application.timings.interface import ServicePort
from ci.core.performance.domain.requests.types import Timings


@dataclass(frozen=True, slots=True)
class UseCase:
    service: ServicePort

    def run(self, request: Timings) -> int:
        status = self.service.execute(request)
        return status if status >= 0 else 128 - status
