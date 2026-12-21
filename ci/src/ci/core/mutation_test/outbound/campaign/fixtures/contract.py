from ci.core.mutation_test.domain.requests.types import Campaign

from ..interface import CampaignOutboundPort


def check(port: CampaignOutboundPort) -> None:
    assert port.run(Campaign(("demo",), "output", True, "1/2")) == 37
