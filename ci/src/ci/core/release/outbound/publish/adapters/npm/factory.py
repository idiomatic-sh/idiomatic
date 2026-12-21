from ci.core.release.outbound.publish.adapters.npm.adapter import NpmAdapter
from ci.core.release.outbound.publish.interface import PublishOutboundPort


def new() -> PublishOutboundPort:
    return NpmAdapter()
