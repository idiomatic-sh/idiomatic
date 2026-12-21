from dataclasses import dataclass

from ci.core.mutation_test.application.mutations.interface import ServicePort
from ci.core.mutation_test.domain.requests.types import Mutations


@dataclass(frozen=True, slots=True)
class UseCase:
    service: ServicePort

    def run(self, request: Mutations) -> int:
        status = self.service.execute(request)
        return status if status >= 0 else 128 - status
