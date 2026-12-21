from dataclasses import dataclass

from ci.core.lint_code.application.messages.interface import ServicePort
from ci.core.lint_code.domain.requests.types import Messages


@dataclass(frozen=True, slots=True)
class UseCase:
    service: ServicePort

    def run(self, request: Messages) -> int:
        status = self.service.execute(request)
        return status if status >= 0 else 128 - status
