from dataclasses import dataclass

from ci.core.fuzz.application.campaign.interface import ServicePort
from ci.core.fuzz.domain.requests.types import Campaign


@dataclass(frozen=True, slots=True)
class UseCase:
    service: ServicePort

    def run(self, request: Campaign) -> int:
        status = self.service.execute(request)
        return status if status >= 0 else 128 - status
