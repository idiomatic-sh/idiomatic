from ci.core.unit_test.outbound.defaults.interface import DefaultsOutboundPort
from ci.kernel.packages.interface import PackagesOutboundPort

from .interface import ServicePort
from .service import Service


def new(provider: DefaultsOutboundPort, packages: PackagesOutboundPort) -> ServicePort:
    return Service(provider, packages)
