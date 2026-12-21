from ...interface import BenchesOutboundPort
from .adapter import CargoAdapter


def new() -> BenchesOutboundPort:
    return CargoAdapter()
