from dataclasses import dataclass

from ci.core.lint_architecture.application.compatibility.interface import (
    ServicePort,
)
from ci.core.lint_architecture.domain.requests.types import Compatibility


@dataclass(frozen=True, slots=True)
class UseCase:
    service: ServicePort

    def run(self, request: Compatibility) -> int:
        status = self.service.execute(request)
        return status if status >= 0 else 128 - status
