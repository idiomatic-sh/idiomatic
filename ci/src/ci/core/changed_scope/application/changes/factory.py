from __future__ import annotations

import typing

if typing.TYPE_CHECKING:
    from ci.core.changed_scope.outbound.builds.interface import (
        BuildsOutboundPort as Builds,
    )
    from ci.core.changed_scope.outbound.diff.interface import DiffOutboundPort as Diff
    from ci.core.changed_scope.outbound.manifest.interface import (
        ManifestOutboundPort as Manifest,
    )
    from ci.core.changed_scope.outbound.suites.interface import (
        SuitesOutboundPort as Groups,
    )

from ci.core.changed_scope.application.changes.interface import ServicePort
from ci.core.changed_scope.application.changes.service import Service


def new(diff: Diff, builds: Builds, manifest: Manifest, groups: Groups) -> ServicePort:
    return Service(diff, builds, manifest, groups)
