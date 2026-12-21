from ci.core.secrets.outbound.scan.interface import ScanOutboundPort

from .interface import ServicePort
from .service import Service


def new(provider: ScanOutboundPort) -> ServicePort:
    return Service(provider)
