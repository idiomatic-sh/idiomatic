from ci.core.performance.outbound.timings.interface import TimingsOutboundPort

from .interface import ServicePort
from .service import Service


def new(provider: TimingsOutboundPort) -> ServicePort:
    return Service(provider)
