from dataclasses import dataclass

from ci.core.acceptance_test.application.platform.interface import ServicePort
from ci.core.acceptance_test.domain.requests.types import Platform


@dataclass(frozen=True, slots=True)
class UseCase:
    service: ServicePort

    def run(self, request: Platform) -> int:
        status = self.service.execute(request)
        return status if status >= 0 else 128 - status
