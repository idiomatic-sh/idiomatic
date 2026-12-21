from dataclasses import dataclass

from ci.core.release.application.publish.interface import ServicePort
from ci.core.release.domain.publish.types import Request


@dataclass(frozen=True, slots=True)
class UseCase:
    service: ServicePort

    def run(self, request: Request) -> int:
        return self.service.execute(request)
