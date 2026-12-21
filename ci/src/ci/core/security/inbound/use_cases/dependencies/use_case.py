from dataclasses import dataclass

from ci.core.security.application.dependencies.interface import ServicePort
from ci.core.security.domain.requests.types import Dependencies


@dataclass(frozen=True, slots=True)
class UseCase:
    service: ServicePort

    def run(self, request: Dependencies) -> int:
        status = self.service.execute(request)
        return status if status >= 0 else 128 - status
