from dataclasses import dataclass

from ci.core.release.application.dispatch.interface import ServicePort
from ci.core.release.domain.dispatch.types import Request


@dataclass(frozen=True, slots=True)
class UseCase:
    service: ServicePort

    def run(self, request: Request) -> int:
        return self.service.execute(request)
