from ci.core.lint_code.outbound.messages.interface import MessagesOutboundPort

from .interface import ServicePort
from .service import Service


def new(provider: MessagesOutboundPort) -> ServicePort:
    return Service(provider)
