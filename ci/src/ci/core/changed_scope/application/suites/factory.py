from __future__ import annotations

import typing

if typing.TYPE_CHECKING:
    from ci.core.changed_scope.outbound.manifest.interface import (
        ManifestOutboundPort as Manifest,
    )
    from ci.core.changed_scope.outbound.suites.interface import (
        SuitesOutboundPort as Groups,
    )


from ci.core.changed_scope.application.suites.interface import ServicePort
from ci.core.changed_scope.application.suites.service import Service


def new(manifest: Manifest, groups: Groups) -> ServicePort:
    return Service(manifest, groups)
