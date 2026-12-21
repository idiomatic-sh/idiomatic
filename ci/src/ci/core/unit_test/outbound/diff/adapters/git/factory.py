from ...interface import DiffOutboundPort
from .adapter import GitAdapter


def new() -> DiffOutboundPort:
    return GitAdapter()
