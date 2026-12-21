from ci.core.security.outbound.dependencies.interface import DependenciesOutboundPort

from .interface import ServicePort
from .service import Service


def new(provider: DependenciesOutboundPort) -> ServicePort:
    return Service(provider)
