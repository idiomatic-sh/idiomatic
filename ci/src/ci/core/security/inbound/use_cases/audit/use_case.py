from dataclasses import dataclass

from ci.core.security.application.audit.interface import ServicePort
from ci.core.security.domain.requests.types import Audit


@dataclass(frozen=True, slots=True)
class UseCase:
    service: ServicePort

    def run(self, request: Audit) -> int:
        status = self.service.execute(request)
        return status if status >= 0 else 128 - status
