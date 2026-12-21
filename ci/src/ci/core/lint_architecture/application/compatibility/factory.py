from ci.core.lint_architecture.outbound.compatibility.interface import (
    CompatibilityOutboundPort,
)

from .interface import ServicePort
from .service import Service


def new(provider: CompatibilityOutboundPort) -> ServicePort:
    return Service(provider)
