from ...interface import MeasurementOutboundPort
from .adapter import CargoAdapter


def new() -> MeasurementOutboundPort:
    return CargoAdapter()
