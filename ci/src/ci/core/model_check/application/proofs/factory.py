from ci.core.model_check.outbound.proofs.interface import ProofsOutboundPort

from .interface import ServicePort
from .service import Service


def new(provider: ProofsOutboundPort) -> ServicePort:
    return Service(provider)
