from ...interface import AllocationsOutboundPort
from .adapter import DhatAdapter


def new() -> AllocationsOutboundPort:
    return DhatAdapter()
