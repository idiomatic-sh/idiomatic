from ...interface import DiagnosticsOutboundPort
from .adapter import CargoAdapter


def new() -> DiagnosticsOutboundPort:
    return CargoAdapter()
