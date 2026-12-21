from dataclasses import dataclass

from ci.core.mutation_test.application.campaign.interface import ServicePort
from ci.core.mutation_test.domain.requests.types import Campaign


@dataclass(frozen=True, slots=True)
class UseCase:
    service: ServicePort

    def run(self, request: Campaign) -> int:
        status = self.service.execute(request)
        return status if status >= 0 else 128 - status
