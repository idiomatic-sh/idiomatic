from ...interface import CompatibilityOutboundPort
from .adapter import CargoAdapter


def new() -> CompatibilityOutboundPort:
    return CargoAdapter()
