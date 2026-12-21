from ...interface import DependenciesOutboundPort
from .adapter import CargoAdapter


def new() -> DependenciesOutboundPort:
    return CargoAdapter()
