from ...interface import ScanOutboundPort
from .adapter import BetterleaksAdapter


def new() -> ScanOutboundPort:
    return BetterleaksAdapter()
