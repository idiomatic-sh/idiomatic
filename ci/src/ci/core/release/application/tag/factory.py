from __future__ import annotations

import typing

if typing.TYPE_CHECKING:
    from ci.core.release.outbound.tags.interface import TagsOutboundPort as Tags
    from ci.core.release.outbound.verification.interface import (
        VerificationOutboundPort as Verification,
    )
    from ci.core.release.outbound.versions.interface import (
        VersionsOutboundPort as Manifest,
    )


from ci.core.release.application.tag.interface import ServicePort
from ci.core.release.application.tag.service import Service


def new(verification: Verification, manifest: Manifest, tags: Tags) -> ServicePort:
    return Service(verification, manifest, tags)
