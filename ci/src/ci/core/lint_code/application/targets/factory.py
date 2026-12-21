from ci.core.lint_code.outbound.targets.interface import TargetsOutboundPort
from ci.kernel.packages.interface import PackagesOutboundPort

from .interface import ServicePort
from .service import Service


def new(provider: TargetsOutboundPort, packages: PackagesOutboundPort) -> ServicePort:
    return Service(provider, packages)
