from dataclasses import dataclass

from ci.core.unit_test.application.results.interface import ServicePort
from ci.core.unit_test.domain.requests.types import Results


@dataclass(frozen=True, slots=True)
class UseCase:
    service: ServicePort

    def run(self, request: Results) -> int:
        status = self.service.execute(request)
        return status if status >= 0 else 128 - status
