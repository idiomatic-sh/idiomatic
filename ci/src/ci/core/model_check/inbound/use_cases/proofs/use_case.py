from dataclasses import dataclass

from ci.core.model_check.application.proofs.interface import ServicePort
from ci.core.model_check.domain.requests.types import Proofs


@dataclass(frozen=True, slots=True)
class UseCase:
    service: ServicePort

    def run(self, request: Proofs) -> int:
        status = self.service.execute(request)
        return status if status >= 0 else 128 - status
