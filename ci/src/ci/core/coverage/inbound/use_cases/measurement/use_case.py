from dataclasses import dataclass

from ci.core.coverage.application.measurement.interface import ServicePort
from ci.core.coverage.domain.requests.types import Measurement


@dataclass(frozen=True, slots=True)
class UseCase:
    service: ServicePort

    def run(self, request: Measurement) -> int:
        status = self.service.execute(request)
        return status if status >= 0 else 128 - status
