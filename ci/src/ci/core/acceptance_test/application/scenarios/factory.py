from ci.core.acceptance_test.outbound.scenarios.interface import ScenariosOutboundPort
from ci.kernel.packages.interface import PackagesOutboundPort

from .interface import ServicePort
from .service import Service


def new(provider: ScenariosOutboundPort, packages: PackagesOutboundPort) -> ServicePort:
    return Service(provider, packages)
