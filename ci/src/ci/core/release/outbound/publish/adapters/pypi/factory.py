from ci.core.release.outbound.publish.adapters.pypi.adapter import PypiAdapter
from ci.core.release.outbound.publish.interface import PublishOutboundPort


def new() -> PublishOutboundPort:
    return PypiAdapter()
