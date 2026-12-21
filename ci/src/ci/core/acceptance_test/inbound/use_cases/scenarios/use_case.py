from dataclasses import dataclass

from ci.core.acceptance_test.application.scenarios.interface import ServicePort
from ci.core.acceptance_test.domain.requests.types import Scenarios


@dataclass(frozen=True, slots=True)
class UseCase:
    service: ServicePort

    def run(self, request: Scenarios) -> int:
        status = self.service.execute(request)
        return status if status >= 0 else 128 - status
