from dataclasses import dataclass

from ci.core.unit_test.application.affected.interface import ServicePort
from ci.core.unit_test.domain.requests.types import Affected


@dataclass(frozen=True, slots=True)
class UseCase:
    service: ServicePort

    def run(self, request: Affected) -> int:
        status = self.service.execute(request)
        return status if status >= 0 else 128 - status
