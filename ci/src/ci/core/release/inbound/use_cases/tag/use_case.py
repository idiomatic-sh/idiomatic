from dataclasses import dataclass

from ci.core.release.application.tag.interface import ServicePort
from ci.core.release.domain.tag.types import Request


@dataclass(frozen=True, slots=True)
class UseCase:
    service: ServicePort

    def run(self, request: Request) -> str:
        return self.service.execute(request)
