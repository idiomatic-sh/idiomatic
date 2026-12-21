from ...interface import ResultsOutboundPort
from .adapter import PytestAdapter


def new() -> ResultsOutboundPort:
    return PytestAdapter()
