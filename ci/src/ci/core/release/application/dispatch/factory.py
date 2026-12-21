from __future__ import annotations

import typing

if typing.TYPE_CHECKING:
    from ci.core.release.outbound.references.interface import (
        ReferencesOutboundPort as Tags,
    )
    from ci.core.release.outbound.workflows.interface import (
        WorkflowsOutboundPort as Workflows,
    )


from ci.core.release.application.dispatch.interface import ServicePort
from ci.core.release.application.dispatch.service import Service


def new(tags: Tags, workflows: Workflows) -> ServicePort:
    return Service(tags, workflows)
