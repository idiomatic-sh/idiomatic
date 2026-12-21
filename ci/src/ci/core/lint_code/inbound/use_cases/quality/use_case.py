from dataclasses import dataclass

from ci.core.lint_code.application.quality.interface import ServicePort
from ci.core.lint_code.domain.requests.types import Quality


@dataclass(frozen=True, slots=True)
class UseCase:
    service: ServicePort

    def run(self, request: Quality) -> int:
        status = self.service.execute(request)
        return status if status >= 0 else 128 - status
