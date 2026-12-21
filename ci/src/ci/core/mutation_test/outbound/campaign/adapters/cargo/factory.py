from ...interface import CampaignOutboundPort
from .adapter import CargoAdapter


def new() -> CampaignOutboundPort:
    return CargoAdapter()
