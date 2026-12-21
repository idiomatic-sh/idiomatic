from __future__ import annotations

import typing

if typing.TYPE_CHECKING:
    from collections.abc import Mapping

    from ci.core.release.outbound.manifest.interface import (
        ManifestOutboundPort as Manifest,
    )
    from ci.core.release.outbound.verification.interface import (
        VerificationOutboundPort as Verification,
    )


from ci.core.release.application.publish.interface import ServicePort
from ci.core.release.application.publish.service import Service
from ci.core.release.application.publish.types import Registry


def new(verification: Verification, manifest: Manifest, registries: Mapping[str, Registry]) -> ServicePort:
    return Service(verification, manifest, registries)
