from ...interface import DefaultsOutboundPort
from .adapter import NextestAdapter


def new() -> DefaultsOutboundPort:
    return NextestAdapter()
