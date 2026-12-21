from ci.core.performance.outbound.allocations.interface import AllocationsOutboundPort

from .interface import ServicePort
from .service import Service


def new(provider: AllocationsOutboundPort) -> ServicePort:
    return Service(provider)
