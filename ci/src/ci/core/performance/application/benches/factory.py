from ci.core.performance.outbound.benches.interface import BenchesOutboundPort
from ci.kernel.packages.interface import PackagesOutboundPort

from .interface import ServicePort
from .service import Service


def new(provider: BenchesOutboundPort, packages: PackagesOutboundPort) -> ServicePort:
    return Service(provider, packages)
