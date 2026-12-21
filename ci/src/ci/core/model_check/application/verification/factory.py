from ci.kernel.suites.interface import SuitesOutboundPort

from .interface import ServicePort
from .service import Service


def new(provider: SuitesOutboundPort) -> ServicePort:
    return Service(provider)
