from ...interface import CorpusOutboundPort
from .adapter import CargoAdapter


def new() -> CorpusOutboundPort:
    return CargoAdapter()
