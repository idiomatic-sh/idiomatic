from ...interface import TimingsOutboundPort
from .adapter import PairedAdapter


def new() -> TimingsOutboundPort:
    return PairedAdapter()
