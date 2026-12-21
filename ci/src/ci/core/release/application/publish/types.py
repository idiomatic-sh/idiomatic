from __future__ import annotations

import dataclasses
import typing

if typing.TYPE_CHECKING:
    from ci.core.release.outbound.build.interface import BuildOutboundPort as Build
    from ci.core.release.outbound.publish.interface import (
        PublishOutboundPort as Publish,
    )
    from ci.core.release.outbound.smoke.interface import SmokeOutboundPort as Smoke


@dataclasses.dataclass(frozen=True)
class Registry:
    """A registry's steps: its build, its smoke when the build made something to install, and its publish when something else uploads."""

    build: Build
    smoke: Smoke | None
    publish: Publish | None
