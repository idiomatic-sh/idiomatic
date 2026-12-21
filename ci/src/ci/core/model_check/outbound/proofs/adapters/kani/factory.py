from ...interface import ProofsOutboundPort
from .adapter import KaniAdapter


def new() -> ProofsOutboundPort:
    return KaniAdapter()
