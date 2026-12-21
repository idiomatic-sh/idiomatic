from ci.core.coverage.outbound.measurement.interface import MeasurementOutboundPort
from ci.kernel.packages.interface import PackagesOutboundPort

from .interface import ServicePort
from .service import Service


def new(provider: MeasurementOutboundPort, packages: PackagesOutboundPort) -> ServicePort:
    return Service(provider, packages)
