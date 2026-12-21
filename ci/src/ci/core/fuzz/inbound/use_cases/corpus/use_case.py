from dataclasses import dataclass

from ci.core.fuzz.application.corpus.interface import ServicePort
from ci.core.fuzz.domain.requests.types import Corpus


@dataclass(frozen=True, slots=True)
class UseCase:
    service: ServicePort

    def run(self, request: Corpus) -> int:
        status = self.service.execute(request)
        return status if status >= 0 else 128 - status
