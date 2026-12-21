from ...interface import ScenariosOutboundPort
from .adapter import CargoAdapter


def new() -> ScenariosOutboundPort:
    return CargoAdapter()
