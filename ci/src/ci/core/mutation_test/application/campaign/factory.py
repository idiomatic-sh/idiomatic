from ci.core.mutation_test.outbound.campaign.interface import CampaignOutboundPort

from .interface import ServicePort
from .service import Service


def new(provider: CampaignOutboundPort) -> ServicePort:
    return Service(provider)
