from ...interface import RunnerOutboundPort
from .adapter import NextestAdapter


def new() -> RunnerOutboundPort:
    return NextestAdapter()
