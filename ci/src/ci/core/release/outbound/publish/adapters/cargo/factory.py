from __future__ import annotations

import typing

from ci.core.release.outbound.publish.adapters.cargo.adapter import CargoAdapter
from ci.core.release.outbound.publish.interface import PublishOutboundPort

if typing.TYPE_CHECKING:
    from ci.core.release.outbound.registry.interface import RegistryOutboundPort


def new(registry: RegistryOutboundPort) -> PublishOutboundPort:
    return CargoAdapter(registry)
