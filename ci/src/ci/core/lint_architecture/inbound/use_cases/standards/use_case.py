from dataclasses import dataclass

from ci.core.lint_architecture.application.standards.interface import ServicePort
from ci.core.lint_architecture.domain.requests.types import Standards


@dataclass(frozen=True, slots=True)
class UseCase:
    service: ServicePort

    def run(self, request: Standards) -> int:
        status = self.service.execute(request)
        return status if status >= 0 else 128 - status
