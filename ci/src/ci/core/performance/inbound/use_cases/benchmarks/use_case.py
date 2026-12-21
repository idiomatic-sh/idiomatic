from dataclasses import dataclass

from ci.core.performance.application.benchmarks.interface import ServicePort
from ci.core.performance.domain.requests.types import Benchmarks


@dataclass(frozen=True, slots=True)
class UseCase:
    service: ServicePort

    def run(self, request: Benchmarks) -> int:
        status = self.service.execute(request)
        return status if status >= 0 else 128 - status
