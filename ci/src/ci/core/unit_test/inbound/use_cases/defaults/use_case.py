from dataclasses import dataclass

from ci.core.unit_test.application.defaults.interface import ServicePort
from ci.core.unit_test.domain.requests.types import Defaults


@dataclass(frozen=True, slots=True)
class UseCase:
    service: ServicePort

    def run(self, request: Defaults) -> int:
        status = self.service.execute(request)
        return status if status >= 0 else 128 - status
