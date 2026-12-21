from ci.core.release.outbound.publish.adapters.cargo.adapter import CargoAdapter
from ci.core.release.outbound.publish.interface import PublishOutboundPort


def new() -> PublishOutboundPort:
    return CargoAdapter()
