from ...interface import MessagesOutboundPort
from .adapter import CommitizenAdapter


def new() -> MessagesOutboundPort:
    return CommitizenAdapter()
