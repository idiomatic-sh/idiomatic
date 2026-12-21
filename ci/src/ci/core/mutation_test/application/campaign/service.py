from dataclasses import dataclass

from ci.core.mutation_test.domain.requests.types import Campaign
from ci.core.mutation_test.outbound.campaign.interface import CampaignOutboundPort


@dataclass(frozen=True, slots=True)
class Service:
    provider: CampaignOutboundPort

    def execute(self, request: Campaign) -> int:
        return self.provider.run(request)
