from dataclasses import dataclass, field

from ci.core.mutation_test.domain.requests.types import Campaign

from ..interface import CampaignOutboundPort
from ..types import ExitStatus


@dataclass
class FakeCampaign(CampaignOutboundPort):
    status: ExitStatus
    calls: list[Campaign] = field(default_factory=list)

    def run(self, request: Campaign) -> ExitStatus:
        self.calls.append(request)
        return self.status
