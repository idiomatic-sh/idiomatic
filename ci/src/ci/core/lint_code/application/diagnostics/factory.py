from ci.core.lint_code.outbound.diagnostics.interface import DiagnosticsOutboundPort

from .interface import ServicePort
from .service import Service


def new(provider: DiagnosticsOutboundPort) -> ServicePort:
    return Service(provider)
