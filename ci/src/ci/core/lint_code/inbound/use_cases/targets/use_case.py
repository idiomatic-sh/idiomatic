from dataclasses import dataclass

from ci.core.lint_code.application.targets.interface import ServicePort
from ci.core.lint_code.domain.requests.types import Targets


@dataclass(frozen=True, slots=True)
class UseCase:
    service: ServicePort

    def run(self, request: Targets) -> int:
        status = self.service.execute(request)
        return status if status >= 0 else 128 - status
