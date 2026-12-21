from ...interface import TargetsOutboundPort
from .adapter import CargoAdapter


def new() -> TargetsOutboundPort:
    return CargoAdapter()
