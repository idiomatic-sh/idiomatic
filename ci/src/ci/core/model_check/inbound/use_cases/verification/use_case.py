from dataclasses import dataclass

from ci.core.model_check.application.verification.interface import ServicePort
from ci.core.model_check.domain.requests.types import Verification


@dataclass(frozen=True, slots=True)
class UseCase:
    service: ServicePort

    def run(self, request: Verification) -> int:
        status = self.service.execute(request)
        return status if status >= 0 else 128 - status
